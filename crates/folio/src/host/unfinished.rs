//! What the person typed in the window and did not send (SPEC §4), beside the event log
//! ([`Service::Unfinished`]). It is the window's own note: no command and no event reads it,
//! and the agent never gets it.
//!
//! Every change is made under the document's lock on what the file holds now, and written whole.
//! A file that this folio cannot read (damaged, or of a newer folio) is never written over.

use std::fs;
use std::io;
use std::path::Path;

use folio_core::{Anchor, ContentVersion, MessageKind, PartRange, Selected, ThreadId};
use folio_ui::{Place, Unfinished};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use super::store::Fault;
use super::store::{Service, lock_as_it_is, steady, write_atomic_by};
use super::{DocFile, Result, now, unknown};

/// The version of the file.
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Notes {
    folio_unfinished: u32,
    items: Vec<Item>,
}

/// [`Unfinished`] as the file has it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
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
    /// The words it is about, where the place does not say them all. Those of a question tell it
    /// from another one at the same place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selected: Option<Selected>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum At {
    Ask(Anchor),
    AskPart { block: String, words: PartRange },
    Reply(ThreadId),
    Own(String),
    Edit(String),
}

impl From<&Place> for At {
    fn from(p: &Place) -> At {
        match p.first().clone() {
            Place::AskWide { first, .. } => At::from(&*first),
            Place::Ask(a) => At::Ask(a),
            Place::AskPart { block, words } => At::AskPart { block, words },
            Place::Reply(t) => At::Reply(t),
            Place::Own(b) => At::Own(b),
            Place::Edit(b) => At::Edit(b),
        }
    }
}

impl From<At> for Place {
    fn from(p: At) -> Place {
        match p {
            At::Ask(a) => Place::Ask(a),
            At::AskPart { block, words } => Place::AskPart { block, words },
            At::Reply(t) => Place::Reply(t),
            At::Own(b) => Place::Own(b),
            At::Edit(b) => Place::Edit(b),
        }
    }
}

impl From<&Unfinished> for Item {
    fn from(u: &Unfinished) -> Item {
        Item {
            place: At::from(&u.place),
            text: u.text.clone(),
            base: u.base,
            name: u.name.clone(),
            source: u.source.clone(),
            start: u.start.clone(),
            kind: (u.kind != MessageKind::Question).then_some(u.kind),
            selected: u.place.selected().cloned(),
        }
    }
}

impl Item {
    /// The place in the window's words: a question has all its words in it.
    fn at(&self) -> Place {
        Place::from(self.place.clone()).with(self.selected.clone())
    }
}

impl From<Item> for Unfinished {
    fn from(i: Item) -> Unfinished {
        Unfinished {
            place: i.at(),
            text: i.text,
            base: i.base,
            name: i.name,
            source: i.source,
            start: i.start,
            kind: i.kind.unwrap_or_default(),
        }
    }
}

/// The unfinished input of one document.
#[derive(Clone)]
pub struct Shelf {
    doc: DocFile,
    fault: Option<Fault>,
}

impl Shelf {
    pub fn of(doc: &DocFile) -> Shelf {
        Shelf {
            doc: doc.clone(),
            fault: None,
        }
    }

    pub fn with_fault(mut self, fault: Fault) -> Shelf {
        self.fault = Some(fault);
        self
    }

    /// Everything kept, in the order it was begun; nothing when there is no file.
    pub fn read(&self) -> Result<Vec<Unfinished>> {
        Ok(self.items()?.into_iter().map(Unfinished::from).collect())
    }

    /// The words selected for the kept input, by its place.
    pub fn selections(&self) -> Result<Vec<(Place, Selected)>> {
        let all = self.items()?.into_iter();
        Ok(all.filter_map(|i| Some((i.at(), i.selected?))).collect())
    }

    fn items(&self) -> Result<Vec<Item>> {
        steady(&self.doc, |p| Shelf::read_at(&p.place(Service::Unfinished)))
    }

    fn read_at(path: &Path) -> Result<Vec<Item>> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) if e.kind() != io::ErrorKind::InvalidData => return Err(e.into()),
            Err(e) => return Err(unknown(path, &e.to_string())),
        };
        let value: Value = serde_json::from_str(&text).map_err(|e| unknown(path, &e.to_string()))?;
        let version = &value["folio_unfinished"];
        if *version != VERSION {
            return Err(unknown(path, &format!("its version is {version}")));
        }
        let notes = Notes::deserialize(&value).map_err(|e| unknown(path, &e.to_string()))?;
        // The next write would lose what is not in `Notes`.
        if serde_json::to_value(&notes).ok() != Some(value) {
            return Err(unknown(path, "it has parts this folio does not know"));
        }
        Ok(notes.items)
    }

    /// Keeps `item` in place of the one at the same place; the words selected for a reply stay.
    pub fn keep(&self, item: &Unfinished) -> Result<()> {
        let mut new = Item::from(item);
        self.change(|all| match all.iter_mut().find(|i| i.at() == item.place) {
            Some(old) => {
                new.selected = old.selected.take();
                *old = new;
            }
            None => all.push(new),
        })
    }

    /// Keeps the words selected for the input of one place.
    pub fn select(&self, place: &Place, selected: Option<&Selected>) -> Result<()> {
        self.change(|all| {
            if let Some(i) = all.iter_mut().find(|i| i.at() == *place) {
                i.selected = selected.cloned();
            }
        })
    }

    /// Takes away the input of one place.
    pub fn discard(&self, place: &Place) -> Result<()> {
        self.change(|all| all.retain(|i| i.at() != *place))
    }

    fn change(&self, f: impl FnOnce(&mut Vec<Item>)) -> Result<()> {
        let held = lock_as_it_is(&self.doc, now())?;
        let path = held.paths().place(Service::Unfinished);
        let mut all = Shelf::read_at(&path)?;
        let before = all.clone();
        f(&mut all);
        if all == before {
            return Ok(());
        }
        let notes = Notes {
            folio_unfinished: VERSION,
            items: all,
        };
        let text = serde_json::to_string_pretty(&notes).map_err(io::Error::other)?;
        let go_on = |s| self.fault.as_ref().map_or(Ok(()), |f| f(s));
        Ok(write_atomic_by(&path, text, &go_on)?)
    }
}
