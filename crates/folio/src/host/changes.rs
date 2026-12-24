//! What the agent changed since the person read it (SPEC §4): `changes.json` in the document's
//! state, for each block with such a change the words the person read last, the words the agent
//! left, where a removed block stood, and the reasons the agent gave. The document has none of it.
//!
//! Only [`follow`] adds a change, after the file is written and under its lock. Whatever else
//! differs is not the agent's: the person's op, or an edit by hand that folio finds when the block
//! is no more as the agent left it. It goes into the words the person read ([`mix`]).

mod mix;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;

use folio_core::{
    Author, BlockChange, ChangeKind, Choice, Document, Kind, MessageId, MessageKind, Op, Passage, Reason,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::store::{Lock, Paths, lock, steady, write_atomic};
use super::{DocFile, HostError, Result, merge, now, read, writable};

/// The version of the file.
const VERSION: u32 = 1;

/// The most characters of an explanation.
pub const LONGEST: usize = 300;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Item {
    block: String,
    kind: ChangeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before: Option<Passage>,
    /// As the agent left it, or as it was at the last look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    now: Option<Passage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reasons: Vec<Reason>,
    /// The number of the agent's last edit of it.
    edit: u64,
}

/// The file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Unread {
    folio_changes: u32,
    /// The number of the agent's last edit; it only grows.
    edits: u64,
    /// The blocks in order with the removed ones in their places; empty when none is removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    order: Vec<String>,
    items: Vec<Item>,
}

impl Default for Unread {
    fn default() -> Unread {
        Unread {
            folio_changes: VERSION,
            edits: 0,
            order: Vec::new(),
            items: Vec::new(),
        }
    }
}

fn passage(doc: &Document, id: &str) -> Option<Passage> {
    doc.block(id).map(Passage::of)
}

impl Item {
    /// The same block is `now` after somebody who is not the agent changed it. False: nothing of
    /// the agent's is left.
    fn mixed(&mut self, now: Option<Passage>) -> bool {
        let (now, was) = match (now, &self.now) {
            (None, None) => return true,
            (Some(now), Some(was)) => (now, was),
            // The person took the block out, or put one with its id back.
            _ => return false,
        };
        if now != *was {
            self.before = match (&self.before, self.kind) {
                (Some(before), _) => Some(mix::baseline(before, was, &now)),
                (None, _) => mix::own_words(was, &now),
            };
            self.now = Some(now);
        }
        !self.read_already()
    }

    /// It reads as it did.
    fn read_already(&self) -> bool {
        match (&self.before, &self.now) {
            (Some(a), Some(b)) => a.reads_as(b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }

    fn version(&self) -> String {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        let hash = Sha256::digest(&bytes);
        hash[..16].iter().map(|b| format!("{b:02x}")).collect()
    }
}

impl Unread {
    fn read(paths: &Paths) -> Result<Unread> {
        let path = paths.changes();
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Unread::default()),
            Err(e) if e.kind() != io::ErrorKind::InvalidData => return Err(e.into()),
            Err(e) => return Err(super::unknown(&path, &e.to_string())),
        };
        let value: Value = serde_json::from_str(&text).map_err(|e| super::unknown(&path, &e.to_string()))?;
        let version = &value["folio_changes"];
        if *version != VERSION {
            return Err(super::unknown(&path, &format!("its version is {version}")));
        }
        let unread = Unread::deserialize(&value).map_err(|e| super::unknown(&path, &e.to_string()))?;
        // The next write would lose what is not in `Unread`.
        if serde_json::to_value(&unread).ok() != Some(value) {
            return Err(super::unknown(&path, "it has parts this folio does not know"));
        }
        Ok(unread)
    }

    fn write(&self, paths: &Paths) -> Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        Ok(write_atomic(&paths.changes(), &text)?)
    }

    fn removed(&self) -> BTreeSet<&str> {
        let gone = self.items.iter().filter(|i| i.now.is_none());
        gone.map(|i| i.block.as_str()).collect()
    }

    /// The blocks of `doc` with the removed ones in their places.
    fn places(&self, doc: &Document) -> Vec<String> {
        let here: Vec<&str> = doc.blocks.iter().map(|b| b.id.as_str()).collect();
        let was: Vec<&str> = self.order.iter().map(String::as_str).collect();
        let removed = self.removed();
        let mut all = merge::order(&here, &was);
        all.retain(|id| here.contains(id) || removed.contains(id));
        all.into_iter().map(str::to_owned).collect()
    }

    /// `doc` is the document after changes that are not the agent's.
    fn others(&mut self, doc: &Document) {
        self.order = self.places(doc);
        self.items.retain_mut(|i| i.mixed(passage(doc, &i.block)));
        self.forget_places();
    }

    /// The order says only where the removed blocks stood.
    fn forget_places(&mut self) {
        if self.removed().is_empty() {
            self.order.clear();
        }
    }

    /// The agent made `after` of `before`; `why` are its reasons for block `target`.
    fn agents(&mut self, before: &Document, after: &Document, target: Option<&str>, why: &[Reason]) {
        let order = self.places(before);
        let mut ids: Vec<&str> = before.blocks.iter().map(|b| b.id.as_str()).collect();
        ids.extend(after.blocks.iter().map(|b| b.id.as_str()));
        let mut done = BTreeSet::new();
        for id in ids.into_iter().filter(|id| done.insert(*id)) {
            let (was, now) = (passage(before, id), passage(after, id));
            let at = self.items.iter().position(|i| i.block == id);
            if was.as_ref().zip(now.as_ref()).is_some_and(|(a, b)| a.reads_as(b)) {
                if let Some(at) = at {
                    self.items[at].now = now;
                }
                continue;
            }
            let at = at.unwrap_or_else(|| {
                self.items.push(Item {
                    block: id.to_owned(),
                    kind: ChangeKind::Changed,
                    before: was,
                    now: None,
                    reasons: Vec::new(),
                    edit: 0,
                });
                self.items.len() - 1
            });
            self.edits += 1;
            let item = &mut self.items[at];
            item.kind = match (&item.before, &now) {
                (_, None) => ChangeKind::Removed,
                (None, _) => ChangeKind::Added,
                // An added block with words of the person in it is still an added one.
                (Some(_), _) if item.kind == ChangeKind::Added => ChangeKind::Added,
                _ => ChangeKind::Changed,
            };
            item.now = now;
            item.edit = self.edits;
            if target == Some(id) {
                for r in why {
                    if !item.reasons.contains(r) {
                        item.reasons.push(r.clone());
                    }
                }
            }
            if item.read_already() {
                self.items.remove(at);
            }
        }
        self.order = order;
        self.order = self.places(after);
        self.forget_places();
    }

    /// The changes in the order of `doc`.
    fn list(&self, doc: &Document) -> Vec<BlockChange> {
        let mut out = Vec::new();
        let mut last: Option<String> = None;
        for id in self.places(doc) {
            let here = doc.block(&id).is_some();
            if let Some(i) = self.items.iter().find(|i| i.block == id) {
                out.push(BlockChange {
                    block: id.clone(),
                    kind: i.kind,
                    version: i.version(),
                    before: i.before.clone(),
                    now: i.now.clone(),
                    after: last.clone().filter(|_| !here),
                    reasons: i.reasons.clone(),
                });
            }
            if here {
                last = Some(id);
            }
        }
        out
    }
}

/// The changes of the agent the person has not read, in the order of the page. It writes nothing.
pub fn list(file: &DocFile) -> Result<Vec<BlockChange>> {
    let mut unread = steady(file, Unread::read)?;
    if unread.items.is_empty() {
        return Ok(Vec::new());
    }
    let doc = read(file)?.doc;
    unread.others(&doc);
    Ok(unread.list(&doc))
}

/// The number of the agent's last edit of each block with an unread change. The numbers only grow,
/// and nothing the person does makes one.
pub fn edits(file: &DocFile) -> Result<BTreeMap<String, u64>> {
    let unread = steady(file, Unread::read)?;
    Ok(unread.items.into_iter().map(|i| (i.block, i.edit)).collect())
}

/// The person read these changes: (block, [`BlockChange::version`]). One that is not as they saw it
/// any more stays.
pub fn acknowledge(file: &DocFile, seen: &[(String, String)]) -> Result<()> {
    let held = lock(file, now())?;
    let mut unread = Unread::read(held.paths())?;
    unread.others(&writable(file, read(file)?)?.doc);
    let items = unread.items.len();
    let is = |i: &Item| seen.iter().any(|(b, v)| *b == i.block && *v == i.version());
    unread.items.retain(|i| !is(i));
    if unread.items.len() == items {
        return Ok(());
    }
    unread.forget_places();
    unread.write(held.paths())
}

/// Follows a write of the file: `before` was on the disk, `after` is there now, by an op of `by`.
pub(super) fn follow(held: &Lock, (before, after): (&Document, &Document), by: &By) -> Result<()> {
    let old = Unread::read(held.paths())?;
    let mut unread = old.clone();
    unread.others(before);
    if by.agent {
        unread.agents(before, after, by.target.as_deref(), &by.why);
    } else {
        unread.others(after);
    }
    if unread == old {
        Ok(())
    } else {
        unread.write(held.paths())
    }
}

/// The file has a whole new text (`folio new --force`): nothing in it is a change of what the
/// person read. A text with the same words (`folio fmt`) keeps the changes.
pub(super) fn replaced(held: &Lock, before: Option<&Document>, after: &Document) -> Result<()> {
    let paths = held.paths();
    let words = |d: &Document| -> Vec<(String, Passage)> {
        let all = d.blocks.iter();
        all.map(|b| (b.id.clone(), Passage::of(b))).collect()
    };
    if before.is_some_and(|b| words(b) == words(after)) || !paths.changes().exists() {
        return Ok(());
    }
    let old = Unread::read(paths)?;
    Unread {
        edits: old.edits,
        ..Unread::default()
    }
    .write(paths)
}

/// Who writes, which block, and why.
pub(super) struct By {
    agent: bool,
    target: Option<String>,
    why: Vec<Reason>,
}

impl By {
    pub fn of(op: &Op, why: Vec<Reason>) -> By {
        By {
            agent: op.by == Author::Agent,
            target: match &op.kind {
                Kind::Revise { block, .. } | Kind::Remove { block, .. } => Some(block.clone()),
                Kind::Add { block, .. } => Some(block.id.clone()),
                _ => None,
            },
            why,
        }
    }
}

impl By {
    /// The same for the history of the blocks.
    pub fn why(&self, doc: &Document, op: &Op) -> super::history::Why {
        super::history::Why::of(doc, op, self.target.clone(), self.why.clone())
    }
}

/// Why the agent changes a block, as it says itself (`--reason…`); folio never guesses it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Because {
    /// A decision and its answer: an option by its label, id or number, or [`Because::OWN`].
    pub decision: Option<(String, String)>,
    /// An instruction of the person.
    pub message: Option<MessageId>,
    pub text: Option<String>,
}

impl Because {
    /// The name of a decision's own answer.
    pub const OWN: &str = "own";

    /// The reasons in the document as it is. One that is not true there is refused.
    pub(super) fn find(&self, doc: &Document, by: Author) -> Result<Vec<Reason>> {
        let mut out = Vec::new();
        if *self != Because::default() && by != Author::Agent {
            return Err(HostError::Usage("a reason goes with a change of the agent".into()));
        }
        if let Some((block, choice)) = &self.decision {
            out.push(decision(doc, block, choice)?);
        }
        if let Some(id) = &self.message {
            let m = doc
                .thread(&id.thread)
                .and_then(|t| t.message(id))
                .ok_or_else(|| HostError::NotFound(format!("message {id} does not exist")))?;
            if m.author != Author::Person || m.kind != Some(MessageKind::Instruction) {
                return Err(HostError::Refused(format!("message {id} is not an instruction")));
            }
            out.push(Reason::Instruction(id.clone()));
        }
        if let Some(text) = &self.text {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() || text.chars().count() > LONGEST {
                return Err(HostError::Usage(format!("--reason is 1 to {LONGEST} characters")));
            }
            out.push(Reason::Text(text));
        }
        Ok(out)
    }
}

fn decision(doc: &Document, block: &str, choice: &str) -> Result<Reason> {
    let find = || super::option_index(doc, block, choice);
    let d = doc
        .block(block)
        .ok_or_else(|| HostError::NotFound(format!("block {block} does not exist")))?
        .content
        .decision()
        .ok_or_else(|| HostError::Refused(format!("block {block} is text, not a decision")))?;
    let (option, named) = match (&d.own, find()) {
        (Some(own), Err(_)) if choice == Because::OWN => (None, Choice::Own(own.clone())),
        (own, found) => {
            let i = found?;
            if own.is_some() || d.chosen != Some(i) {
                return Err(HostError::Superseded(format!(
                    "{choice} is not the answer of {block}; read the document again"
                )));
            }
            let o = &d.options[i];
            (o.id.clone(), Choice::Option(o.label.clone()))
        }
    };
    Ok(Reason::Decision {
        block: block.to_owned(),
        option,
        choice: named,
    })
}
