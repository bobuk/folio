//! An op that comes with an id and may come again (SPEC §10): the person's, from a paired device.
//! Its answer can be lost, and folio can end between any two writes, so the op, all its files and
//! its receipt are one change.
//!
//! The op is made on copies of the document and of folio's files about it, in `actions/stage`.
//! Then the manifest is written: from that moment the action is done, whatever happens next. Only
//! then the copies go to their places, the receipt is added and the manifest goes. Whoever takes
//! the document's lock next finishes what was broken off ([`recover`]), so nobody writes between
//! the parts of one action. Only a plain editor does, since it takes no lock: its edit is merged
//! as at any write ([`super::merge`]), and never lost.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use folio_core::markdown::{Include, clean_copy, parse};
use folio_core::{ContentVersion, Document, Op};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::store::{Lock, Paths, Service, lock, own_folder, write_atomic};
use super::{
    Applied, Because, DocFile, HostError, Me, Result, apply_locked, history, merge, owner, read, settled, write_doc,
};

/// The files an op may change, in the order they are written.
const FILES: [Service; 5] = [
    Service::Base,
    Service::Changes,
    Service::History,
    Service::Events,
    Service::Status,
];

/// How far an action is. A test ends it there, as if the process was killed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    /// The op is made on the copies; nobody can know of it yet.
    Staged,
    /// The manifest is on the disk: the action is done.
    Prepared,
    Document,
    Base,
    Changes,
    History,
    Events,
    Status,
    Receipt,
    /// The manifest is gone; only the answer is left to send.
    Cleared,
}

impl Boundary {
    pub const ALL: [Boundary; 10] = [
        Boundary::Staged,
        Boundary::Prepared,
        Boundary::Document,
        Boundary::Base,
        Boundary::Changes,
        Boundary::History,
        Boundary::Events,
        Boundary::Status,
        Boundary::Receipt,
        Boundary::Cleared,
    ];

    fn after(file: Service) -> Boundary {
        match file {
            Service::Base => Boundary::Base,
            Service::Changes => Boundary::Changes,
            Service::History => Boundary::History,
            Service::Events => Boundary::Events,
            _ => Boundary::Status,
        }
    }
}

/// Asked at each boundary; an error ends the action there.
pub type GoOn<'a> = &'a dyn Fn(Boundary) -> io::Result<()>;

/// Whose action it is, and what was asked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    /// The id the device gave it.
    pub action: String,
    /// The device's proved key, in hex.
    pub device: String,
    /// The document's id for devices.
    pub document: String,
    /// The op as it came.
    pub request: Value,
}

impl Asked {
    fn same_place(&self, other: &Asked) -> bool {
        (&self.action, &self.device, &self.document) == (&other.action, &other.device, &other.document)
    }
}

/// What is kept of an action: the same one again gets the same answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Receipt {
    #[serde(flatten)]
    asked: Asked,
    answer: Value,
    at: i64,
}

/// What came of [`perform`].
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Now(Value),
    /// It was done before; nothing was written.
    Before(Value),
    /// Another request had this id.
    Reused,
}

/// An action whose files are ready.
#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    folio_action: u32,
    receipt: Receipt,
    /// The answer when an edit by hand came in between and has the same part.
    clash: Value,
    /// The files that changed, by their names in folio's own folder.
    files: Vec<String>,
    document: bool,
    /// The annotations changed: the document is ordinary Markdown, and its text did not.
    annotations: bool,
    /// The conflict copy the op made.
    conflict: Option<String>,
}

const VERSION: u32 = 1;

struct Places {
    dir: PathBuf,
}

impl Places {
    fn of(doc: &DocFile) -> Places {
        Places {
            dir: doc.state().join("actions"),
        }
    }

    fn stage(&self) -> PathBuf {
        self.dir.join("stage")
    }

    fn manifest(&self) -> PathBuf {
        self.stage().join("manifest.json")
    }

    /// The document as it was when the op was made.
    fn before(&self) -> PathBuf {
        self.stage().join("before.md")
    }

    /// What was said about it then, when it is ordinary Markdown ([`super::annotations`]).
    fn said_before(&self) -> PathBuf {
        self.stage().join("before.json")
    }

    fn receipts(&self) -> PathBuf {
        self.dir.join("receipts.jsonl")
    }

    fn read(&self) -> io::Result<Vec<Receipt>> {
        match fs::read_to_string(self.receipts()) {
            // A line that does not read is the half of a write; its action is not over then.
            Ok(t) => Ok(t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    fn keep(&self, new: &Receipt) -> io::Result<()> {
        let mut all = self.read()?;
        if all.iter().any(|r| r.asked.same_place(&new.asked)) {
            return Ok(());
        }
        // The ids of a document that is not shared any more never come again.
        all.retain(|r| r.asked.document == new.asked.document);
        all.push(new.clone());
        let mut text = String::new();
        for r in &all {
            text.push_str(&serde_json::to_string(r)?);
            text.push('\n');
        }
        write_atomic(&self.receipts(), text)
    }

    fn clear(&self) -> io::Result<()> {
        match fs::remove_file(self.manifest()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        sync_dir(&self.stage())?;
        // Without a manifest the rest is nothing; the next action takes it away too.
        let _ = fs::remove_dir_all(self.stage());
        Ok(())
    }
}

fn sync_dir(dir: &Path) -> io::Result<()> {
    if cfg!(unix) {
        File::open(dir)?.sync_all()
    } else {
        Ok(())
    }
}

fn same(a: &Path, b: &Path) -> io::Result<bool> {
    let read = |p: &Path| match fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    Ok(read(a)? == read(b)?)
}

/// The answer to an action that was done already, or `Reused`.
fn known(places: &Places, asked: &Asked) -> Result<Option<Done>> {
    let all = places.read()?;
    let found = all.into_iter().find(|r| r.asked.same_place(asked));
    Ok(found.map(|r| match r.asked.request == asked.request {
        true => Done::Before(r.answer),
        false => Done::Reused,
    }))
}

/// The answer that is kept for `asked`, with nothing done. What was broken off is finished first.
pub fn answer_of(file: &DocFile, asked: &Asked, now: i64) -> Result<Option<Value>> {
    let _held = lock(file, now)?;
    let all = Places::of(file).read()?;
    let found = all.into_iter().find(|r| r.asked.same_place(asked));
    Ok(found.map(|r| r.answer))
}

/// How an action is done.
pub struct Doing<'a, P> {
    /// Asked under the document's lock; what it gives is held until the action is over, so the
    /// right to do it cannot go in the middle.
    pub permit: &'a dyn Fn() -> Result<P>,
    /// The op, on the document as it is now; `None`: there is nothing to change.
    pub op: &'a dyn Fn(&Document) -> Result<Option<Op>>,
    /// The answer to keep; `None`: nothing is, and the same action may be tried again.
    pub answer: &'a dyn Fn(&Result<Option<Applied>>) -> Option<Value>,
    pub go_on: GoOn<'a>,
}

/// Does `asked` once at `now`, as [`super::apply`] does an op. Repeated, also after folio was killed
/// anywhere in it, it gives the first answer again and writes nothing.
pub fn perform<P>(file: &DocFile, asked: &Asked, how: &Doing<P>, now: i64) -> Result<Done> {
    let held = lock(file, now)?;
    let _permit = (how.permit)()?;
    let places = Places::of(file);
    if let Some(done) = known(&places, asked)? {
        return Ok(done);
    }
    let stage = places.stage();
    if stage.exists() {
        fs::remove_dir_all(&stage)?;
    }
    let real = held.paths();
    let copies = real.staged(&stage);
    let (said, said_copy) = (real.annotations(), copies.annotations());
    own_folder(said_copy.parent().unwrap_or(&stage))?;
    for (from, to) in pairs(real, &copies) {
        if from.exists() {
            fs::copy(from, to)?;
        }
    }
    fs::copy(&copies.file, places.before()).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => HostError::Missing(real.file.clone()),
        _ => e.into(),
    })?;
    if said.exists() {
        fs::copy(said, &said_copy)?;
        fs::copy(&said_copy, places.said_before())?;
    }
    let out = {
        let staged = held.staged(copies.clone());
        make(&staged, how, now)
    };
    let Some(answer) = (how.answer)(&out) else {
        let _ = fs::remove_dir_all(&stage);
        return match out {
            Err(e) => Err(e),
            Ok(_) => Err(HostError::Refused("the action has no answer".into())),
        };
    };
    let clash = HostError::Clash {
        what: "the document".into(),
        kept: PathBuf::new(),
    };
    let mut manifest = Manifest {
        folio_action: VERSION,
        receipt: Receipt {
            asked: asked.clone(),
            answer: answer.clone(),
            at: now,
        },
        clash: (how.answer)(&Err(clash)).unwrap_or(Value::Null),
        files: Vec::new(),
        document: false,
        annotations: false,
        conflict: None,
    };
    // A refused op too: it leaves the history of an edit by hand it found, and one that clashed
    // the parts that did not.
    manifest.document = !same(&places.before(), &copies.file)?;
    manifest.annotations = !same(&places.said_before(), &said_copy)?;
    for f in FILES {
        if !same(&real.place(f), &copies.place(f))? {
            manifest.files.push(f.name().into());
        }
    }
    if let Some(copy) = copies.conflicts().first() {
        let name = real.name_of(&real.conflict(now)).unwrap_or_default();
        fs::rename(copy, stage.join("kept.md"))?;
        manifest.conflict = Some(name);
    }
    (how.go_on)(Boundary::Staged)?;
    write_atomic(
        &places.manifest(),
        serde_json::to_string(&manifest).map_err(io::Error::other)?,
    )?;
    sync_dir(&stage)?;
    (how.go_on)(Boundary::Prepared)?;
    let answer = finish(&held, &places, &manifest, how.go_on, now)?;
    Ok(Done::Now(answer))
}

fn pairs<'a>(real: &Paths, copies: &Paths) -> impl Iterator<Item = (PathBuf, PathBuf)> + use<'a> {
    let files = FILES.map(|f| (real.place(f), copies.place(f)));
    [(real.file.clone(), copies.file.clone())].into_iter().chain(files)
}

fn make<P>(staged: &Lock, how: &Doing<P>, now: i64) -> Result<Option<Applied>> {
    let doc = settled(&read(&staged.paths().file)?);
    let Some(op) = (how.op)(&doc)? else { return Ok(None) };
    owner::check(&Me::default(), staged.paths(), &doc, &op)?;
    apply_locked(staged, op, &Because::default(), now).map(Some)
}

/// Finishes the action that was broken off, for a caller that has just taken the lock.
pub(super) fn recover(held: &Lock, now: i64) -> Result<()> {
    let places = Places::of(held.doc());
    let text = match fs::read_to_string(places.manifest()) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    match serde_json::from_str::<Manifest>(&text) {
        Ok(m) if m.folio_action == VERSION => finish(held, &places, &m, &|_| Ok(()), now).map(drop),
        // It was written whole, so another folio made it. The person's document must go on.
        _ => {
            let aside = held.paths().free(|n| format!("unfinished-action{n}"));
            Ok(fs::rename(places.stage(), aside)?)
        }
    }
}

/// Puts the files of `m` in their places. Broken off anywhere, it does the same again.
fn finish(held: &Lock, places: &Places, m: &Manifest, go_on: GoOn, now: i64) -> Result<Value> {
    if let Some(r) = places
        .read()?
        .into_iter()
        .find(|r| r.asked.same_place(&m.receipt.asked))
    {
        // Only the manifest was left.
        places.clear()?;
        return Ok(r.answer);
    }
    let (real, copies) = (held.paths(), held.paths().staged(&places.stage()));
    let mut receipt = m.receipt.clone();
    if let Some(name) = &m.conflict {
        write_atomic(&real.inside(name), fs::read(places.stage().join("kept.md"))?)?;
    }
    let text = match m.document {
        true => document(real, places, m)?,
        false if m.annotations => annotations(real, places, m)?,
        false => Text::Ready,
    };
    go_on(Boundary::Document)?;
    if text == Text::Clash {
        receipt.answer = m.clash.clone();
    } else {
        for f in FILES {
            if m.files.iter().any(|n| n == f.name()) {
                write_atomic(&real.place(f), fs::read(copies.place(f))?)?;
            }
            go_on(Boundary::after(f))?;
        }
        if text == Text::Merged {
            // The base is folio's own write until here, so the history tells the edit by hand from it.
            let _ = history::look(real, &read(&real.file)?.doc, now);
            write_atomic(&real.base(), fs::read(&real.file)?)?;
        }
    }
    places.keep(&receipt)?;
    go_on(Boundary::Receipt)?;
    places.clear()?;
    go_on(Boundary::Cleared)?;
    Ok(receipt.answer)
}

/// The version of every decision, by the id of its block.
pub type Decided = BTreeMap<String, ContentVersion>;

pub fn decided(doc: &Document) -> Decided {
    let all = doc.blocks.iter().filter(|b| b.content.decision().is_some());
    all.map(|b| (b.id.clone(), b.content_version())).collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Text {
    /// The document has the action, or had it before a later edit by hand.
    Ready,
    /// It has the action and an edit by hand that is not in folio's base.
    Merged,
    /// An edit by hand has the same part: it stays as it is.
    Clash,
}

/// Brings the action into the document. A plain editor takes no lock, so the file may be neither
/// the one the op was made on nor the one it made.
fn document(real: &Paths, places: &Places, m: &Manifest) -> Result<Text> {
    let copies = real.staged(&places.stage());
    if same(&real.file, &places.before())? {
        write_atomic(&real.file, fs::read(&copies.file)?)?;
        return Ok(Text::Ready);
    }
    // The base is written after the document: with it in place the document had the action, and
    // whatever the person did to it since is theirs.
    let landed = m.files.iter().any(|n| n == Service::Base.name()) && same(&real.base(), &copies.base())?;
    if landed || same(&real.file, &copies.file)? {
        return Ok(Text::Ready);
    }
    let (before, after) = (read(&places.before())?.doc, read(&copies.file)?.doc);
    let disk = fs::read_to_string(&real.file).ok().map(|t| parse(&t));
    let disk = disk.filter(|d| d.folio && !d.has_errors());
    // Nobody finishes a decision that changed at the last moment. There is nothing of theirs to
    // keep: the document stays open, and they look again.
    let finishes = after.done() && !before.done();
    if finishes && disk.as_ref().is_some_and(|d| decided(&d.doc) != decided(&before)) {
        return Ok(Text::Clash);
    }
    let merged = disk.map(|disk| {
        // It does not matter whether the file had the action: what both have is there once.
        let m = merge::merge3(&before, &disk.doc, &after);
        (disk, m)
    });
    let whole = matches!(&merged, Some((_, m)) if m.clashes.is_empty() && m.lost.is_empty());
    if !whole {
        write_atomic(&aside(real, m), fs::read(&copies.file)?)?;
    }
    match merged {
        Some((disk, m)) if m.clashes.is_empty() => {
            let base = fs::read(real.base()).ok();
            write_doc(real, &disk, &m.doc)?;
            // Not yet: see `landed`.
            if let Some(base) = base {
                write_atomic(&real.base(), base)?;
            }
            Ok(Text::Merged)
        }
        _ => Ok(Text::Clash),
    }
}

/// Brings the action into what is said about ordinary Markdown. An edit of the text is no
/// matter: the threads find their words again at the next reading. Only something put in the place
/// of the annotations, or a text that is folio's own now, holds no place for the action.
fn annotations(real: &Paths, places: &Places, m: &Manifest) -> Result<Text> {
    let copies = real.staged(&places.stage());
    let (there, new) = (real.annotations(), copies.annotations());
    if super::annotations::ordinary(&real.file) {
        if same(&there, &new)? {
            return Ok(Text::Ready);
        }
        if same(&there, &places.said_before())? {
            write_atomic(&there, fs::read(new)?)?;
            return Ok(Text::Ready);
        }
    }
    // For a person to read: the text with all that was said, the action too.
    let all = Include {
        options: true,
        discussion: true,
    };
    write_atomic(&aside(real, m), clean_copy(&read(&copies.file)?, all))?;
    Ok(Text::Clash)
}

/// Where the version with the action goes when the file has something else there. The same name
/// when it is written again.
fn aside(real: &Paths, m: &Manifest) -> PathBuf {
    let id: String = m.receipt.asked.action.chars().take(16).collect();
    real.inside(&format!("conflict-{}-{id}.md", super::store::stamp(m.receipt.at)))
}
