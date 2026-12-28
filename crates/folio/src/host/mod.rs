//! The file host: a Markdown file as a folio document (SPEC §4, §5). Plain functions over a
//! path ([`load`], [`pending`]) or, where folio's own files matter, over a [`DocFile`] that
//! [`Home::doc`] gives ([`apply`], [`events_since`], [`working`], [`picks::working`],
//! [`Reader`]). The CLI and the window's host both use them. [`catalog`] is the list of
//! documents.
//!
//! A write takes the document's lock, reads the file, checks the op's preconditions, applies
//! it, writes a temp file, fsyncs and renames. When the file differs from the base (the last
//! version folio wrote) a plain editor changed it: the op is made on the base and merged three
//! ways (see [`merge`]); a clash keeps the disk's part and puts folio's version into a conflict
//! file. Where all these files are: [`store`]. Ordinary Markdown is a document too, and only what
//! is said about it is written: [`annotations`].

pub mod actions;
pub mod annotations;
pub mod binding;
#[cfg(all(unix, feature = "window"))]
pub mod call;
pub mod catalog;
pub mod changes;
pub mod copy;
pub mod events;
pub mod history;
pub mod home;
#[cfg(all(unix, feature = "window"))]
pub mod launch;
pub mod limits;
pub mod merge;
mod migration;
pub mod owner;
pub mod picks;
pub mod processes;
pub mod reader;
pub mod revert;
#[cfg(all(unix, feature = "window"))]
pub mod runner;
pub mod share;
pub mod speaker;
pub mod status;
pub mod store;
pub mod tasks;
#[cfg(feature = "window")]
pub mod unfinished;

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use folio_core::markdown::{Diagnostic, Parsed, Severity, Unwritable, canonical, claims_folio, parse};
use folio_core::{
    Action, Author, Changes, ContentVersion, Document, InstructionState, Kind, MessageId, Op, Outcome, Policy,
    Readiness,
};

pub use changes::Because;
pub use events::{Event, EventKind, Pending};
pub use home::{DocFile, Home, files_root};
pub use owner::Me;
pub use reader::Reader;
pub use store::Paths;

/// The rules of a standalone file.
pub const POLICY: Policy = Policy::standalone();

/// Why the host refused; each has an exit code of SPEC §5.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("{}: no such file", .0.display())]
    Missing(PathBuf),
    /// It names folio in its front matter, and does not read as folio's.
    #[error("{} is not a folio file (no `folio: 1` in its front matter); `folio check` says what is wrong", .0.display())]
    NotFolio(PathBuf),
    #[error("{} has errors; fix them first (`folio check`)", .0.display())]
    Check(PathBuf, Vec<Diagnostic>),
    /// Its tasks come after Done.
    #[error("the document is not done, so it has no tasks yet: {why}")]
    Unfinished { readiness: Box<Readiness>, why: String },
    #[error("the document is done; its result stands (reopen it to change it)")]
    Done(Box<Outcome>),
    #[error(transparent)]
    Core(#[from] folio_core::Error),
    #[error(transparent)]
    Unwritable(#[from] Unwritable),
    /// A file beside the document that this folio cannot read and never writes over.
    #[error("{0}")]
    Unknown(String),
    #[error("{what} changed in the file too: the file's version stays, yours is in {}; redo on the new text", .kept.display())]
    Clash { what: String, kept: PathBuf },
    /// The event is not the person's current choice any more; the message names the current one.
    #[error("{0}")]
    Superseded(String),
    /// Another agent answers the document now, or has since the caller read it.
    #[error("{0}")]
    Taken(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Refused(String),
    #[error("{0}")]
    Usage(String),
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl HostError {
    pub fn exit_code(&self) -> i32 {
        match self {
            HostError::Missing(_) | HostError::NotFound(_) => 3,
            HostError::NotFolio(_) => 6,
            HostError::Check(..) => 7,
            HostError::Unfinished { .. } => 4,
            HostError::Done(_) | HostError::Unwritable(_) | HostError::Unknown(_) => 4,
            HostError::Refused(_) | HostError::Taken(_) => 4,
            HostError::Core(e) => e.exit_code().code(),
            HostError::Clash { .. } | HostError::Superseded(_) => 5,
            HostError::Usage(_) => 2,
            HostError::Io(_) => 1,
        }
    }
}

impl HostError {
    /// In the window's words: core errors as they are, the rest as refusals.
    pub fn into_core(self) -> folio_core::Error {
        match self {
            HostError::Core(e) => e,
            other => folio_core::Error::Refused {
                rule: "file",
                message: other.to_string(),
            },
        }
    }
}

pub type Result<T> = std::result::Result<T, HostError>;

/// Reads a document: a folio file (errors in it are allowed: they are diagnostics), or ordinary
/// Markdown with what is kept about it. A file that names folio in its front matter and does not
/// read as folio's is neither.
pub fn read(file: &Path) -> Result<Parsed> {
    let src = std::fs::read_to_string(file).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => HostError::Missing(file.to_path_buf()),
        _ => HostError::Io(e),
    })?;
    let p = parse(&src);
    if p.folio {
        return Ok(p);
    }
    if claims_folio(&src) {
        return Err(HostError::NotFolio(file.to_path_buf()));
    }
    annotations::parse(file, &src)
}

/// The document of `p` with every thread at its words. A plain editor may have moved them, so
/// the agent, the window and an op get the place where they are; the file learns it at the next
/// write. A done document stays as it was when it was done.
pub fn settled(p: &Parsed) -> Document {
    let mut doc = p.doc.clone();
    settle(&mut doc);
    doc
}

fn settle(doc: &mut Document) {
    if !doc.done() {
        doc.settle_anchors();
    }
}

/// Reads the document of a file, its threads [`settled`]. Writes nothing.
pub fn document(file: &Path) -> Result<Document> {
    Ok(settled(&read(file)?))
}

/// The file has no errors: folio may write it.
pub fn writable(file: &Path, p: Parsed) -> Result<Parsed> {
    if p.has_errors() {
        let errors = p
            .diagnostics
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        return Err(HostError::Check(file.to_path_buf(), errors));
    }
    Ok(p)
}

/// A document as the agent and the window see it.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// The file as it is; its document has the threads where the file says.
    pub parsed: Parsed,
    document: Document,
    pub readiness: Readiness,
    /// Content versions by block: the bases of `revise`, `suggest`, `pick`.
    pub versions: BTreeMap<String, ContentVersion>,
}

impl Snapshot {
    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn into_document(self) -> Document {
        self.document
    }
}

pub fn load(file: &Path) -> Result<Snapshot> {
    let parsed = read(file)?;
    let document = settled(&parsed);
    Ok(Snapshot {
        readiness: document.readiness(&POLICY),
        versions: document
            .blocks
            .iter()
            .map(|b| (b.id.clone(), b.content_version()))
            .collect(),
        parsed,
        document,
    })
}

/// What an applied op did.
#[derive(Clone, Debug)]
pub struct Applied {
    /// The document as the file reads now.
    pub document: Document,
    pub changes: Changes,
    /// The events it logged.
    pub events: Vec<Event>,
    /// Where folio's version went when the file had lost parts.
    pub conflict: Option<PathBuf>,
    /// Parts of folio's last version the file had lost.
    pub lost: Vec<String>,
    /// Why the change is not kept for the person to see ([`changes`]); the file is written.
    pub untracked: Option<String>,
    /// Why its versions are not in the history ([`history`]); the file is written.
    pub unsaved: Option<String>,
    /// How to take it back, when the person did it.
    pub action: Option<Action>,
}

fn core(doc: &Document, op: Op) -> Result<Changes> {
    folio_core::apply(doc, op, &POLICY).map_err(|e| match e {
        folio_core::Error::Refused { rule: "done", .. } => HostError::Done(Box::new(doc.outcome())),
        e => HostError::Core(e),
    })
}

/// Applies `op` to the file at `now` (seconds since 1970), under its lock.
pub fn apply(file: &DocFile, op: Op, now: i64) -> Result<Applied> {
    apply_as(&Me::default(), file, op, now)
}

/// [`apply`] for `me`: an op of an agent is refused while another one answers the document.
pub fn apply_as(me: &Me, file: &DocFile, op: Op, now: i64) -> Result<Applied> {
    apply_because(me, file, op, &Because::default(), now)
}

/// [`apply_as`] with the agent's reasons, which the window shows with the change. A reason that is
/// not true in the document refuses the op.
pub fn apply_because(me: &Me, file: &DocFile, op: Op, why: &Because, now: i64) -> Result<Applied> {
    let held = store::lock(file, now)?;
    owner::check(me, held.paths(), &read(file)?.doc, &op)?;
    apply_locked(&held, op, why, now)
}

/// [`apply_because`] for a caller that holds the lock.
fn apply_locked(held: &store::Lock, op: Op, why: &Because, now: i64) -> Result<Applied> {
    let paths = held.paths();
    let disk = writable(held.doc(), read(&paths.file)?)?;
    if disk.ordinary() {
        return annotations::apply(held, &disk, op, why, now);
    }
    let mut versions = history::look(paths, &disk.doc, now);
    // Words the person picked, or a suggestion they were shown, are checked in the file as it is
    // now: in an older version they may be there and in the file gone, or their option may have
    // no id there. So is a block to remove: by hand it may have got a thread, or another block that
    // depends on it.
    let on_disk = matches!(
        op.kind.plain(),
        Kind::AskPart { .. }
            | Kind::Reanchor { .. }
            | Kind::ReanchorPart { .. }
            | Kind::Accept { .. }
            | Kind::Remove { .. }
            | Kind::Undo { .. }
    );
    let by = changes::By::of(&op, why.find(&disk.doc, op.by)?);
    let cause = by.why(&disk.doc, &op);
    let base = std::fs::read_to_string(paths.base())
        .ok()
        .filter(|b| b != disk.source())
        .map(|b| parse(&b))
        .filter(|b| b.folio && !b.has_errors());
    let effect = picks::Effect::of(&disk.doc, &op);
    let done = revert::Done::by(paths, &disk.doc, &op);
    let mut conflict = None;
    let mut lost = Vec::new();
    let ours = base
        .as_ref()
        .filter(|_| !on_disk)
        .and_then(|b| folio_core::apply(&b.doc, op.clone(), &POLICY).ok());
    let (changes, doc) = match (base, ours) {
        (Some(b), Some(c)) => {
            let m = merge::merge3(&b.doc, &disk.doc, &c.document);
            if !m.clashes.is_empty() || !m.lost.is_empty() {
                let kept = paths.conflict(now);
                store::write_atomic(&kept, b.print(&c.document))?;
                conflict = Some(kept);
            }
            lost = m.lost;
            if let (Some(what), Some(kept)) = (m.clashes.first(), &conflict) {
                // What did not clash is written: a choice beside the clash still is an event.
                let document = write_doc(paths, &disk, &m.doc)?;
                // The clash is what the caller must hear, not a change that could not be kept.
                let _ = changes::follow(held, (&disk.doc, &document), &by);
                if let Ok(log) = &mut versions {
                    let _ = log.record(paths, (&disk.doc, &document), &cause, now);
                }
                effect.record(held, (&disk.doc, &document), c.text_changed, now)?;
                return Err(HostError::Clash {
                    what: what.clone(),
                    kept: kept.clone(),
                });
            }
            (c, m.doc)
        }
        (base, _) => {
            let c = core(&settled(&disk), op)?;
            if let Some(b) = base {
                lost = merge::merge3(&b.doc, &disk.doc, &b.doc).lost;
                if !lost.is_empty() {
                    let kept = paths.conflict(now);
                    store::write_atomic(&kept, b.source())?;
                    conflict = Some(kept);
                }
            }
            let doc = c.document.clone();
            (c, doc)
        }
    };
    let document = write_doc(paths, &disk, &doc)?;
    let followed = changes::follow(held, (&disk.doc, &document), &by);
    let saved = versions.and_then(|mut log| {
        log.record(paths, (&disk.doc, &document), &cause, now)?;
        Ok(log.last())
    });
    let events = effect.record(held, (&disk.doc, &document), changes.text_changed, now)?;
    let last = *saved.as_ref().unwrap_or(&0);
    let action = done.and_then(|d| d.action(&settled(&disk), &document, &events, last, now));
    Ok(Applied {
        document,
        changes,
        events,
        conflict,
        lost,
        untracked: followed.err().map(|e| e.to_string()),
        unsaved: saved.err().map(|e| e.to_string()),
        action,
    })
}

/// Writes `doc` over `disk` when it differs, and keeps the result as the base. Threads whose
/// words moved are written where they are now; that alone writes nothing. Returns what the file
/// reads as.
fn write_doc(paths: &Paths, disk: &Parsed, doc: &Document) -> Result<Document> {
    let was = settled(disk);
    let mut doc = doc.clone();
    settle(&mut doc);
    if canonical(&doc) == canonical(&was) {
        store::write_atomic(&paths.base(), disk.source())?;
        return Ok(was);
    }
    let out = disk.write(&doc)?;
    store::write_atomic(&paths.file, &out)?;
    store::write_atomic(&paths.base(), &out)?;
    Ok(parse(&out).doc)
}

/// Writes new text over the file under its lock (`folio fmt`, `folio new --force`), as the base
/// too. Gives back why the versions of its blocks could not be kept, when they could not.
pub fn replace(file: &DocFile, text: &str) -> Result<Option<String>> {
    replace_at(file, text, now())
}

/// [`replace`] at `now`.
pub fn replace_at(file: &DocFile, text: &str, now: i64) -> Result<Option<String>> {
    let held = store::lock(file, now)?;
    let before = std::fs::read_to_string(file).ok().map(|t| parse(&t));
    let sound = before.as_ref().filter(|p| p.folio && !p.has_errors()).map(|p| &p.doc);
    let versions = match sound {
        Some(doc) => history::look(held.paths(), doc, now),
        None => history::Log::read(held.paths()),
    };
    store::write_atomic(file, text)?;
    let before = (before.as_ref().map(|p| &p.doc), sound);
    written_anew(&held, before, versions, text, now)
}

/// Writes a new document under its lock, as the base too; false when a file is there.
pub fn create(file: &DocFile, text: &str) -> Result<bool> {
    let now = now();
    let held = store::lock(file, now)?;
    if !store::write_new(file, text)? {
        return Ok(false);
    }
    // One that was at this path before left its history.
    let versions = history::Log::read(held.paths());
    written_anew(&held, (None, None), versions, text, now)?;
    Ok(true)
}

/// The file has the new text `text` now: the base, the history and what the person has not read
/// follow. `before` is the document that was there, as it read and when it had no errors.
fn written_anew(
    held: &store::Lock,
    (before, sound): (Option<&Document>, Option<&Document>),
    versions: Result<history::Log>,
    text: &str,
    now: i64,
) -> Result<Option<String>> {
    let paths = held.paths();
    store::write_atomic(&paths.base(), text)?;
    let after = parse(text).doc;
    let blank = Document::default();
    let was = sound.unwrap_or(&blank);
    let saved = versions.and_then(|mut log| log.record(paths, (was, &after), &history::Why::replaced(), now));
    changes::replaced(held, before, &after)?;
    Ok(saved.err().map(|e| e.to_string()))
}

/// Every pending question and open instruction of the file.
pub fn pending(file: &Path) -> Result<Vec<Pending>> {
    Ok(events::pending(&document(file)?))
}

/// Logs what a plain editor did: a `question` event for each pending question the log has none
/// for, the events of instructions ([`events::missed`]), and `done` for a document done by hand.
pub fn reconcile(file: &DocFile, now: i64) -> Result<()> {
    read(file)?;
    // Under the lock: a writer that came between would look like an editor.
    let held = store::lock(file, now)?;
    let paths = held.paths();
    let p = read(file)?;
    if !p.has_errors() && !p.ordinary() {
        // The next write or look at the history says why when it cannot be.
        let _ = history::look(paths, &p.doc, now);
    }
    let doc = settled(&p);
    let log = events::read(&paths.events());
    let known = |m: &MessageId| log.iter().any(|e| e.message.as_ref() == Some(m));
    let mut add: Vec<Event> = events::pending(&doc)
        .iter()
        .filter(|p| p.state != Some(InstructionState::Open) && !known(&p.message))
        .filter_map(|p| events::message(&doc, &p.message, EventKind::Question, now))
        .collect();
    if !doc.done() {
        let missed = events::missed(&doc, &log, now);
        if !missed.is_empty() {
            status::update(&held, |s| s.start_again(&missed))?;
        }
        add.extend(missed);
    }
    let logged = |e: &Event| e.event == EventKind::Done && Some(e.at) >= doc.meta.done_at;
    if doc.done() && !log.iter().any(logged) {
        let mut e = Event::new(EventKind::Done, now);
        e.result = Some(Box::new(doc.outcome()));
        add.push(e);
    }
    events::append(&paths.events(), add)?;
    Ok(())
}

/// The events after `cursor` (all with none) and the new cursor: the last id in the log.
pub fn events_since(file: &DocFile, cursor: Option<u64>) -> (Vec<Event>, u64) {
    let log = events::of(file);
    let last = log.last().map_or(0, |e| e.id);
    let after = log.into_iter().filter(|e| cursor.is_none_or(|c| e.id > c)).collect();
    (after, last)
}

/// The agent works on message `to` (`folio working --to`): that question or instruction is
/// acknowledged, no other. A call that comes after the answer or the report changes nothing.
pub fn working(file: &DocFile, to: &MessageId, note: Option<&str>, now: i64) -> Result<()> {
    working_as(&Me::default(), file, to, note, now)
}

/// [`working`] for `me`; refused as [`apply_as`] is.
pub fn working_as(me: &Me, file: &DocFile, to: &MessageId, note: Option<&str>, now: i64) -> Result<()> {
    read(file)?;
    let held = store::lock(file, now)?;
    owner::speaks(me, held.paths(), &status::read(held.paths()))?;
    let doc = document(file)?;
    let m = doc
        .thread(&to.thread)
        .and_then(|t| t.message(to))
        .ok_or_else(|| HostError::NotFound(format!("message {to} does not exist")))?;
    if m.author != Author::Person {
        return Err(HostError::Refused(format!("message {to} is not the person's")));
    }
    if doc.done() {
        return Err(HostError::Done(Box::new(doc.outcome())));
    }
    if !events::pending(&doc).iter().any(|p| p.message == *to) {
        return Ok(());
    }
    let id = to.to_string();
    status::update(&held, |s| {
        s.acked.entry(id.clone()).or_insert(now);
        let note = note.unwrap_or_default().to_string();
        s.working.insert(id, status::Working { note, at: now });
        s.active = Some(now);
    })?;
    Ok(())
}

/// Option `option` of decision `block`: by its label, its id or its number from 1.
pub fn option_index(doc: &Document, block: &str, option: &str) -> Result<usize> {
    let d = doc
        .block(block)
        .ok_or_else(|| HostError::NotFound(format!("block {block} does not exist")))?
        .content
        .decision()
        .ok_or_else(|| HostError::Refused(format!("block {block} is text, not a decision")))?;
    let named = |o: &folio_core::DecisionOption| o.id.as_ref().is_some_and(|id| id.as_str() == option);
    if let Some(i) = d.options.iter().position(|o| o.label == option) {
        return Ok(i);
    }
    if let Some(i) = d.options.iter().position(named) {
        return Ok(i);
    }
    match option.parse::<usize>() {
        Ok(n) if (1..=d.options.len()).contains(&n) => Ok(n - 1),
        _ => Err(HostError::NotFound(format!("block {block} has no option {option}"))),
    }
}

/// One of folio's own files that this folio cannot read is never written over.
fn unknown(path: &Path, why: &str) -> HostError {
    HostError::Unknown(format!(
        "{} is not a file this folio can read ({why}); it stays as it is, move it away to go on",
        path.display()
    ))
}

/// Seconds since 1970.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
