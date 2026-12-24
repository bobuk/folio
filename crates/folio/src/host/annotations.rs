//! Ordinary Markdown as a document (SPEC §4): its text is never written. What people and agents
//! say about it is kept beside it, in `.folio/<whole file name>.annotations.json`, from the first
//! thing somebody says; until then nothing is there. folio's other files about it are in folio's
//! own folder, as for every document, and the lock, the log and the status work the same.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use folio_core::markdown::{Checklist, LostChoice, Notes, Parsed, claims_folio, parse_plain};
use folio_core::{Document, Kind, Op};
use serde::{Deserialize, Serialize};

use super::store::{self, Lock, Paths, write_atomic};
use super::{Applied, Because, DocFile, HostError, Result, changes, core, home, now, picks, read, settled, unknown};

/// The version of the file this folio writes.
const VERSION: u32 = 1;

/// The file as it is on the disk.
#[derive(Serialize, Deserialize)]
struct Kept {
    folio_annotations: u32,
    /// The document's name, for a person who looks into the file.
    file: String,
    #[serde(flatten)]
    notes: Notes,
}

/// Where the annotations of `file` are: beside the file itself, also when `file` is a link.
pub fn path(file: &Path) -> PathBuf {
    let file = home::normalize(file).unwrap_or_else(|_| file.to_path_buf());
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".annotations.json");
    file.parent().unwrap_or(Path::new("/")).join(".folio").join(name)
}

/// The file is there and is not folio's: it is ordinary Markdown.
pub fn ordinary(file: &Path) -> bool {
    fs::read_to_string(file).is_ok_and(|src| !claims_folio(&src))
}

/// What is kept about `file`; nothing when nobody said anything. A file this folio cannot read
/// is an error: it is never written over.
fn kept(file: &Path) -> Result<Notes> {
    let path = path(file);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Notes::default()),
        // `.folio` is no folder: nothing can be kept there.
        Err(e) if e.kind() == io::ErrorKind::NotADirectory => return Ok(Notes::default()),
        Err(e) => return Err(unknown(&path, &e.to_string())),
    };
    let version = serde_json::from_str::<serde_json::Value>(&text)
        .map_err(|e| unknown(&path, &e.to_string()))?
        .get("folio_annotations")
        .and_then(serde_json::Value::as_u64);
    if version != Some(VERSION.into()) {
        let version = version.map_or("no version".to_string(), |v| format!("version {v}"));
        return Err(unknown(&path, &version));
    }
    let kept: Kept = serde_json::from_str(&text).map_err(|e| unknown(&path, &e.to_string()))?;
    Ok(kept.notes)
}

/// Reads `src`, the text of `file`, with what is kept about it.
pub(super) fn parse(file: &Path, src: &str) -> Result<Parsed> {
    Ok(parse_plain(src, &kept(file)?))
}

/// The op writes the text of a document, or offers words to put into it.
fn writes_text(doc: &Document, kind: &Kind) -> bool {
    match kind {
        Kind::Edit { block, .. } => doc.block(block).is_none_or(|b| b.content.decision().is_none()),
        Kind::Write { .. }
        | Kind::Revise { .. }
        | Kind::Add { .. }
        | Kind::Remove { .. }
        | Kind::Tldr { .. }
        | Kind::Suggest { .. }
        | Kind::Accept { .. }
        | Kind::Restore { .. }
        | Kind::Undo { .. } => true,
        _ => false,
    }
}

fn save(paths: &Paths, notes: Notes) -> Result<()> {
    let path = paths.annotations();
    let kept = Kept {
        folio_annotations: VERSION,
        file: paths
            .file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        notes,
    };
    let mut text = serde_json::to_string_pretty(&kept).map_err(io::Error::from)?;
    text.push('\n');
    write_atomic(&path, text).map_err(|e| {
        let why = format!("nothing is saved: {} cannot be written: {e}", path.display());
        HostError::Io(io::Error::new(e.kind(), why))
    })
}

/// Keeps `doc`, made from `disk`; an op that says nothing new writes nothing. Returns what the
/// file reads as.
fn write(paths: &Paths, disk: &Parsed, doc: &Document) -> Result<Document> {
    let was = settled(disk);
    let mut doc = doc.clone();
    super::settle(&mut doc);
    let notes = disk.notes(&doc)?;
    if notes == disk.notes(&was)? {
        return Ok(was);
    }
    save(paths, notes.clone())?;
    Ok(settled(&parse_plain(disk.source(), &notes)))
}

/// Applies `op` to ordinary Markdown `disk`, for a caller that holds the lock.
pub(super) fn apply(held: &Lock, disk: &Parsed, op: Op, why: &Because, now: i64) -> Result<Applied> {
    let before = settled(disk);
    if writes_text(&before, &op.kind) {
        return Err(HostError::Refused(format!(
            "{} is ordinary Markdown: folio never changes its text. Say in an answer what to change, or make it a folio file with `folio fmt`",
            held.paths().file.display()
        )));
    }
    changes::By::of(&op, why.find(&before, op.by)?);
    let effect = picks::Effect::of(&before, &op);
    let changes = core(&before, op)?;
    let document = write(held.paths(), disk, &changes.document)?;
    let events = effect.record(held, (&before, &document), changes.text_changed, now)?;
    Ok(Applied {
        document,
        changes,
        events,
        conflict: None,
        lost: Vec::new(),
        untracked: None,
        unsaved: None,
        action: None,
    })
}

/// The lists of `file` that the person may make decisions; none in a folio file.
pub fn checklists(file: &DocFile) -> Result<Vec<Checklist>> {
    let p = read(file)?;
    Ok(if p.doc.done() { Vec::new() } else { p.checklists() })
}

/// Decisions whose list `file` does not have as it was; none in a folio file.
pub fn lost_choices(file: &DocFile) -> Result<Vec<LostChoice>> {
    Ok(read(file)?.lost_choices())
}

/// The person makes `list` a decision. One mark in it is the choice; with more they `pick` one;
/// with none it waits for a choice. It is one write: with no consent the list stays text.
pub fn agree(file: &DocFile, list: &Checklist, pick: Option<usize>) -> Result<()> {
    agree_at(file, list, pick, now())
}

/// [`agree`] at `now`.
pub fn agree_at(file: &DocFile, list: &Checklist, pick: Option<usize>, now: i64) -> Result<()> {
    let held = store::lock(file, now)?;
    let disk = read(file)?;
    if !disk.ordinary() {
        return Err(HostError::Refused(format!(
            "{} is a folio file: its decisions are in it",
            file.display()
        )));
    }
    let before = settled(&disk);
    if before.done() {
        return Err(HostError::Done(Box::new(before.outcome())));
    }
    let option = match (pick, list.marked().as_slice()) {
        (Some(option), _) => Some(option),
        (None, []) => None,
        (None, [one]) => Some(*one),
        (None, many) => {
            let count = many.len();
            return Err(HostError::Refused(format!("{count} options are marked: choose one")));
        }
    };
    let (notes, block) = disk.agree(&before, list)?;
    let agreed = parse_plain(disk.source(), &notes);
    let Some(option) = option else {
        return save(held.paths(), notes);
    };
    let doc = settled(&agreed);
    let op = Op::person(Kind::Pick {
        block,
        option,
        base: None,
    });
    let effect = picks::Effect::of(&doc, &op);
    let changes = core(&doc, op)?;
    let after = write(held.paths(), &agreed, &changes.document)?;
    effect.record(&held, (&doc, &after), changes.text_changed, now)?;
    Ok(())
}
