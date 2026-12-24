//! What the agent changed since the person read it (SPEC §7), for a host that follows it
//! ([`crate::Host::changes`]): the marks of the blocks, their count and the way to the next one, the
//! comparison opened under a block, and when a change counts as read. The host keeps what was read;
//! the window says «read» only about the very version it shows. Nothing here writes to the
//! document.

pub mod compare;
mod places;
mod sight;
mod table;
mod view;

use std::collections::{BTreeMap, BTreeSet};

use folio_core::{BlockChange, ChangeKind, Document, Passage, Section};
use rune::{ElementInfo, Tx};

use crate::host::{Host, Snapshot};
use crate::navigation::ABOVE;
use crate::parts::block_key;
use crate::places::{Target, index, place_key, words_of};
use crate::win::{Window, snapshot};
use compare::Comparison;
use places::Places;
use sight::Sight;

pub(crate) use view::{edge, gone, label, mark, next_button, panel, parts, reason, row_words, sign, trouble};

/// A change the page shows as not read.
struct Unread {
    change: BlockChange,
    /// Where in the block it is seen.
    places: Places,
}

/// A comparison the person opened: it stays as it was then, until they close it.
struct Open {
    change: BlockChange,
    comparison: Comparison,
}

/// A removed block that still has its row on the page: not read yet, or open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Gone {
    pub block: String,
    pub after: Option<String>,
    pub section: Option<Section>,
}

#[derive(Default)]
pub(crate) struct Changes {
    /// The host follows the changes; else the window marks a block by the document's own `seen`.
    pub on: bool,
    unread: Vec<Unread>,
    open: BTreeMap<String, Open>,
    gone: Vec<Gone>,
    /// The change the person came to last; one that went gives way to the place before it.
    at: Option<Target>,
    pub sight: Sight,
    /// Why the host cannot tell the changes, and why it did not take the last ones as read.
    error: Option<String>,
    refused: Option<String>,
    /// Said to be read: not said again by itself, whatever the host made of it.
    told: BTreeSet<(String, String)>,
}

/// What the host said about its changes.
pub(crate) type Told = Option<Result<Vec<BlockChange>, String>>;

/// The document and its changes. They are two questions to the host, so an edit may come between
/// them: it is asked once more.
pub(crate) fn take(host: &dyn Host) -> (Snapshot, Told) {
    let ask = || (snapshot(host), host.changes());
    let all = |(s, told): &(Snapshot, Told)| match told {
        Some(Ok(c)) => c.iter().all(|c| shows(&s.document, c)),
        _ => true,
    };
    let first = ask();
    if all(&first) { first } else { ask() }
}

/// The document has the version this change leads to.
fn shows(d: &Document, c: &BlockChange) -> bool {
    match (d.block(&c.block), &c.now) {
        (Some(b), Some(now)) => Passage::of(b).reads_as(now),
        (None, None) => true,
        _ => false,
    }
}

impl Changes {
    fn unread(&self, block: &str) -> Option<&Unread> {
        self.unread.iter().find(|u| u.change.block == block)
    }

    /// The change marked at a block, read or not.
    fn shown(&self, block: &str) -> Option<&BlockChange> {
        let unread = self.unread(block).map(|u| &u.change);
        unread.or_else(|| self.open.get(block).map(|o| &o.change))
    }

    pub fn count(&self) -> usize {
        self.unread.len()
    }

    /// How a block changed, while that is not read.
    pub fn kind(&self, block: &str) -> Option<ChangeKind> {
        self.unread(block).map(|u| u.change.kind)
    }

    /// The rows of removed blocks: not read yet, and open ones in the places they had.
    fn place_gone(&mut self, d: &Document, old: Option<&Document>) {
        let row = |c: &BlockChange, after: Option<String>| Gone {
            block: c.block.clone(),
            after,
            section: c.before.as_ref().and_then(|p| p.section),
        };
        let unread = self.unread.iter().map(|u| &u.change);
        let mut now: Vec<Gone> = unread
            .filter(|c| c.kind == ChangeKind::Removed)
            .map(|c| row(c, c.after.clone()))
            .collect();
        for (i, was) in self.gone.iter().enumerate() {
            let Some(open) = self.open.get(&was.block) else {
                continue;
            };
            if now.iter().any(|g| g.block == was.block) {
                continue;
            }
            let after = there(d, old, was.after.as_deref());
            // Behind the row that stood before it, when that one is still here.
            let before = self.gone[..i]
                .iter()
                .rev()
                .find_map(|g| now.iter().position(|n| n.block == g.block && n.after == after));
            let first = now.iter().position(|n| n.after == after).unwrap_or(now.len());
            now.insert(before.map_or(first, |p| p + 1), row(&open.change, after));
        }
        self.gone = now;
    }
}

/// Block `id`, else the nearest one before it in the old document that is still there.
fn there(d: &Document, old: Option<&Document>, id: Option<&str>) -> Option<String> {
    let id = id?;
    if d.block(id).is_some() {
        return Some(id.to_owned());
    }
    let old = old?;
    let at = old.blocks.iter().position(|b| b.id == id)?;
    let before = old.blocks[..at].iter().rev().find(|b| d.block(&b.id).is_some());
    before.map(|b| b.id.clone())
}

impl Window {
    /// A new list from the host, for the document the window has now; `old`: the one before it.
    pub(crate) fn take_changes(&mut self, told: Told, old: Option<&Document>) {
        self.changes.on = told.is_some();
        let (list, error) = match told {
            Some(Ok(list)) => (list, None),
            Some(Err(why)) => (Vec::new(), Some(why)),
            None => (Vec::new(), None),
        };
        self.changes.error = error;
        let d = &self.snap.document;
        let parts = self.host.decision_parts();
        let list = list.into_iter().filter(|c| shows(d, c));
        self.changes.unread = list
            .map(|change| Unread {
                places: Places::of(&change, d, parts),
                change,
            })
            .collect();
        // A comparison is of a block that is there, or of one that is gone.
        self.changes
            .open
            .retain(|id, o| d.block(id).is_some() == (o.change.kind != ChangeKind::Removed));
        self.changes.place_gone(d, old);
        let versions = self.changes.unread.iter().map(|u| (&u.change.block, &u.change.version));
        self.changes.sight.shows(versions);
    }

    /// The rows of removed blocks that stand right before (`before`) or after block `id`. A row goes
    /// after the block it stood behind; the first of a section, into its section.
    pub(crate) fn gone_at(&self, id: &str, before: bool) -> Vec<&Gone> {
        let blocks = &self.snap.document.blocks;
        let Some(i) = blocks.iter().position(|b| b.id == id) else {
            return Vec::new();
        };
        let here = |g: &&Gone| {
            let behind = match &g.after {
                Some(a) => blocks.iter().position(|b| &b.id == a),
                None => None,
            };
            let next = behind.map_or(0, |i| i + 1);
            let of = |i: usize| blocks.get(i).is_some_and(|b| b.section == g.section);
            let leads = behind.is_none_or(|b| g.section.is_some() && !of(b) && of(next));
            if leads {
                before && next == i
            } else {
                !before && behind == Some(i)
            }
        };
        self.changes.gone.iter().filter(here).collect()
    }

    /// The rows of removed blocks in a document with no blocks left.
    pub(crate) fn gone_alone(&self) -> Vec<&Gone> {
        let none = self.snap.document.blocks.is_empty();
        self.changes.gone.iter().filter(|_| none).collect()
    }

    /// The name of a removed block: its heading, else its first words.
    pub(crate) fn gone_words(&self, g: &Gone) -> String {
        let was = self.changes.shown(&g.block).and_then(|c| c.before.as_ref());
        let words = was.and_then(|p| words_of(p, self.decision_parts()));
        words.unwrap_or_else(|| g.block.clone())
    }

    /// Every place of the page in its order, with the rows of removed blocks.
    pub(crate) fn order(&self) -> Vec<Target> {
        let rows = |v: Vec<&Gone>| v.into_iter().map(|g| Target::Gone(g.block.clone())).collect::<Vec<_>>();
        let mut out = rows(self.gone_alone());
        let mut after = Vec::new();
        for t in crate::places::order(&self.snap.document) {
            match &t {
                Target::Block(b) => {
                    out.append(&mut after);
                    out.extend(rows(self.gone_at(b, true)));
                    after = rows(self.gone_at(b, false));
                }
                Target::Section(..) => out.append(&mut after),
                _ => {}
            }
            out.push(t);
        }
        out.append(&mut after);
        out
    }

    /// Opens the comparison of the change marked at `block` and says it is read; a second press
    /// closes it. A newer change takes the place of an open one.
    pub(crate) fn toggle_change(&mut self, block: &str) {
        let Some(u) = self.changes.unread(block) else {
            return self.close_change(block);
        };
        let change = u.change.clone();
        let read = (change.block.clone(), change.version.clone());
        let comparison = Comparison::of(change.before.as_ref(), change.now.as_ref());
        self.changes.open.insert(block.to_owned(), Open { change, comparison });
        self.read(vec![read]);
    }

    pub(crate) fn close_change(&mut self, block: &str) {
        self.changes.open.remove(block);
        self.changes.place_gone(&self.snap.document, None);
    }

    /// Tells the host that the person read these versions; a newer one stays marked.
    fn read(&mut self, read: Vec<(String, String)>) {
        if read.is_empty() {
            return;
        }
        self.changes.refused = self.host.read_changes(&read).err();
        self.changes.told.extend(read);
        self.reload();
    }

    /// «Mark all read»: the versions the page shows, not one that came after its last frame.
    pub(crate) fn read_all(&mut self) {
        let all = self.changes.unread.iter().map(|u| &u.change);
        let drawn = all.filter(|c| self.changes.sight.knew(&c.block));
        let read = drawn.map(|c| (c.block.clone(), c.version.clone())).collect();
        self.read(read);
    }

    /// Goes to the next change that is not read, in the order of the page, round and round.
    pub(crate) fn next_change(&mut self, tx: &mut Tx) {
        tx.read_elements(|s: &mut Window, all, tx| s.next_change_from(all, tx));
    }

    fn next_change_from(&mut self, elements: &[ElementInfo], tx: &mut Tx) {
        let all = self.order();
        let is = |t: &Target| match t {
            Target::Block(b) | Target::Gone(b) => self.changes.unread(b).is_some(),
            _ => false,
        };
        let d = &self.snap.document;
        let from = self
            .changes
            .at
            .as_ref()
            .and_then(|t| index(d, &all, t))
            .map_or(0, |i| i + 1);
        let Some(i) = (from..all.len()).chain(0..from).find(|&i| is(&all[i])) else {
            return;
        };
        let target = all[i].clone();
        self.changes.at = Some(target.clone());
        let line = self.far_line(&target, elements);
        self.go_showing(target, line, tx);
    }

    /// The key of the first changed line of a block when the page cannot show it with the block's
    /// top.
    fn far_line(&self, t: &Target, elements: &[ElementInfo]) -> Option<String> {
        let Target::Block(block) = t else { return None };
        let rect = |k: &str| elements.iter().find(|e| e.key.as_deref() == Some(k)).map(|e| e.rect);
        let (page, top) = (rect("page")?, rect(&block_key(block))?);
        let lines = self.changes.unread(block)?.places.found(block, elements);
        let first = lines.into_iter().min_by(|a, b| a.rect[1].total_cmp(&b.rect[1]))?;
        let below = first.rect[1] + first.rect[3].min(40.0) - top[1];
        (below > page[3] - ABOVE).then(|| first.key.clone()).flatten()
    }

    /// After a reload: a change the person came to and that left the page gives way to the place
    /// before it, so the next one is the one after it.
    pub(crate) fn keep_change_place(&mut self, was: &[Target]) {
        let Some(at) = self.changes.at.take() else { return };
        let now = self.order();
        let end = was.iter().position(|t| *t == at).map_or(0, |i| i + 1);
        self.changes.at = was[..end].iter().rev().find(|t| now.contains(t)).cloned();
    }

    /// The key of the element where a change is read when it has no line of its own.
    fn whole_key(&self, block: &str) -> String {
        match self.changes.kind(block) {
            Some(ChangeKind::Removed) => place_key(&self.snap.document, &Target::Gone(block.to_owned())),
            _ => format!("top-{block}"),
        }
    }
}

#[cfg(test)]
mod tests;
