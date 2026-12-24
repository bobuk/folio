//! What the person typed in the window and did not send (SPEC §4):
//! `.folio/<file>.unfinished.json`. It is the window's own note: no command and no event reads
//! it, and the agent never gets it.
//!
//! Every change is made under the document's lock on what the file holds now, and written whole.
//! A file that this folio cannot read (damaged, or of a newer folio) is never written over.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use folio_core::{Anchor, ContentVersion, MessageKind, PartRange, ThreadId};
use folio_ui::{Place, Unfinished};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::store::{Paths, Step, lock, write_atomic_by};
use super::{HostError, Result};

/// The version of the file.
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Notes {
    folio_unfinished: u32,
    items: Vec<Item>,
}

/// [`Unfinished`] as the file has it.
#[derive(Serialize, Deserialize)]
struct Item {
    place: At,
    text: String,
    base: ContentVersion,
    name: String,
    source: String,
    start: String,
    /// Only of an instruction: a record with no kind is a question, as before the kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<MessageKind>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum At {
    Ask(Anchor),
    AskPart { block: String, words: PartRange },
    Reply(ThreadId),
    Own(String),
    Edit(String),
}

impl From<&Unfinished> for Item {
    fn from(u: &Unfinished) -> Item {
        Item {
            place: match u.place.clone() {
                Place::Ask(a) => At::Ask(a),
                Place::AskPart { block, words } => At::AskPart { block, words },
                Place::Reply(t) => At::Reply(t),
                Place::Own(b) => At::Own(b),
                Place::Edit(b) => At::Edit(b),
            },
            text: u.text.clone(),
            base: u.base,
            name: u.name.clone(),
            source: u.source.clone(),
            start: u.start.clone(),
            kind: (u.kind != MessageKind::Question).then_some(u.kind),
        }
    }
}

impl From<Item> for Unfinished {
    fn from(i: Item) -> Unfinished {
        Unfinished {
            place: match i.place {
                At::Ask(a) => Place::Ask(a),
                At::AskPart { block, words } => Place::AskPart { block, words },
                At::Reply(t) => Place::Reply(t),
                At::Own(b) => Place::Own(b),
                At::Edit(b) => Place::Edit(b),
            },
            text: i.text,
            base: i.base,
            name: i.name,
            source: i.source,
            start: i.start,
            kind: i.kind.unwrap_or_default(),
        }
    }
}

/// What a test does at a step of a write: an error ends the write there.
pub type Fault = Arc<dyn Fn(Step) -> io::Result<()> + Send + Sync>;

/// The unfinished input of one document.
#[derive(Clone)]
pub struct Shelf {
    paths: Paths,
    fault: Option<Fault>,
}

impl Shelf {
    pub fn of(file: &Path) -> Shelf {
        Shelf {
            paths: Paths::of(file),
            fault: None,
        }
    }

    pub fn with_fault(mut self, fault: Fault) -> Shelf {
        self.fault = Some(fault);
        self
    }

    /// Everything kept, in the order it was begun; nothing when there is no file.
    pub fn read(&self) -> Result<Vec<Unfinished>> {
        let path = self.paths.unfinished();
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) if e.kind() != io::ErrorKind::InvalidData => return Err(e.into()),
            Err(e) => return Err(unknown(&path, &e.to_string())),
        };
        let value: Value = serde_json::from_str(&text).map_err(|e| unknown(&path, &e.to_string()))?;
        let version = &value["folio_unfinished"];
        if *version != VERSION {
            return Err(unknown(&path, &format!("its version is {version}")));
        }
        let notes = Notes::deserialize(&value).map_err(|e| unknown(&path, &e.to_string()))?;
        // The next write would lose what is not in `Notes`.
        if serde_json::to_value(&notes).ok() != Some(value) {
            return Err(unknown(&path, "it has parts this folio does not know"));
        }
        Ok(notes.items.into_iter().map(Unfinished::from).collect())
    }

    /// Keeps `item` in place of the one at the same place.
    pub fn keep(&self, item: &Unfinished) -> Result<()> {
        self.change(|all| match all.iter_mut().find(|i| i.place == item.place) {
            Some(old) => *old = item.clone(),
            None => all.push(item.clone()),
        })
    }

    /// Takes away the input of one place.
    pub fn discard(&self, place: &Place) -> Result<()> {
        self.change(|all| all.retain(|i| i.place != *place))
    }

    fn change(&self, f: impl FnOnce(&mut Vec<Unfinished>)) -> Result<()> {
        let _held = lock(&self.paths)?;
        let mut all = self.read()?;
        let before = all.clone();
        f(&mut all);
        if all == before {
            return Ok(());
        }
        let notes = Notes {
            folio_unfinished: VERSION,
            items: all.iter().map(Item::from).collect(),
        };
        let text = serde_json::to_string_pretty(&notes).map_err(io::Error::other)?;
        let go_on = |s| self.fault.as_ref().map_or(Ok(()), |f| f(s));
        Ok(write_atomic_by(&self.paths.unfinished(), &text, &go_on)?)
    }
}

fn unknown(path: &Path, why: &str) -> HostError {
    HostError::Refused(format!(
        "{} is not a file this folio can read ({why}); it stays as it is, move it away to go on",
        path.display()
    ))
}
