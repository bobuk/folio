//! What a restore or an undo would do, before it is written (SPEC §4).

use super::{Action, Kind, Op, apply};
use crate::error::{Error, Result};
use crate::model::{ActionKind, Anchor, Block, Document, Passage, Preview, Turn};
use crate::policy::Policy;

/// What the person asks to go back on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Revert {
    /// Puts back saved version `version` of `block`.
    Restore { block: String, version: u64 },
    /// Takes back an action.
    Undo(Box<Action>),
}

impl Revert {
    pub fn block(&self) -> &str {
        match self {
            Revert::Restore { block, .. } => block,
            Revert::Undo(a) => &a.block,
        }
    }
}

/// What lies over an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Over {
    pub why: Error,
    pub left: Option<Passage>,
    pub now: Option<Passage>,
}

/// Why nothing was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// It would do something else by now than the person saw: this.
    Moved(Box<Preview>),
    /// A later change lies over the action: what the action left, and what is there now.
    Over(Box<Over>),
    Refused(Error),
}

impl Stopped {
    /// Why `r` was refused on `doc`, with the words to compare when a later change is the reason.
    pub fn by(e: Error, r: &Revert, doc: &Document) -> Stopped {
        match r {
            Revert::Undo(a) if e.rule().starts_with("undo.") => Stopped::Over(Box::new(Over {
                why: e,
                left: a.left(doc),
                now: a.left(doc).and_then(|_| doc.block(&a.block)).map(Passage::of),
            })),
            _ => Stopped::Refused(e),
        }
    }
}

/// What `op`, a restore or an undo, would do to `doc`. Pure: nothing is kept. The host adds what
/// it knows about the agent ([`Preview::reactions`], [`Preview::kept`]).
pub fn preview(doc: &Document, op: Op, policy: &Policy) -> Result<Preview> {
    let (block, thread) = match &op.kind {
        Kind::Restore { block, .. } => (block.clone(), None),
        Kind::Undo { action, .. } => {
            let closed = action.thread.clone().filter(|_| action.kind == ActionKind::Close);
            (action.block.clone(), closed)
        }
        _ => return Err(Error::refused("preview", "only a restore or an undo has a preview")),
    };
    let mut after = apply(doc, op, policy)?;
    if after.noop {
        return Err(Error::refused("restore.same", "the block says this already"));
    }
    after.document.settle_anchors();
    let after = &after.document;
    let confirmed = |d: &Document| {
        let b = d.block(&block);
        b.and_then(|b| b.content.decision()).is_some_and(|d| d.confirmed())
    };
    let marked = |d: &Document, id: &str| d.block(id).is_some_and(|b| b.rewrite);
    // Another block that waited already, for something else, is no result of this op.
    let its = |b: &&Block| b.id == block || b.depends_on.contains(&block) || !b.rewrite;
    let ids = || doc.blocks.iter().map(|b| &b.id);
    let placed = |d: &Document, a: &Anchor| d.find(a).block().is_some();
    Ok(Preview {
        base: doc.block(&block).map(|b| b.content_version()),
        blocks: doc
            .blocks
            .iter()
            .filter_map(|b| {
                let (now, then) = (Passage::of(b), Passage::of(after.block(&b.id)?));
                (!now.reads_as(&then)).then(|| Turn {
                    block: b.id.clone(),
                    now,
                    then,
                })
            })
            .collect(),
        thread,
        suggestions: after
            .threads
            .iter()
            .flat_map(|t| &t.suggestions)
            .filter(|s| doc.suggestion(&s.id).is_some_and(|(_, old)| old.status != s.status))
            .map(|s| (s.id.clone(), s.status))
            .collect(),
        rewrite: doc
            .blocks
            .iter()
            .filter(its)
            .filter(|b| marked(after, &b.id))
            .map(|b| b.id.clone())
            .collect(),
        settled: ids()
            .filter(|id| marked(doc, id) && !marked(after, id))
            .cloned()
            .collect(),
        homeless: after
            .threads
            .iter()
            .filter(|t| !t.closed() && !placed(after, &t.anchor))
            .filter(|t| doc.thread(&t.id).is_some_and(|old| placed(doc, &old.anchor)))
            .map(|t| t.id.clone())
            .collect(),
        unconfirmed: confirmed(doc) && !confirmed(after),
        ..Preview::default()
    })
}
