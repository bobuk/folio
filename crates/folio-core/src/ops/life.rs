//! Done and back (CM: Accept; its Tickets stay CM's), and what the person changes in a done
//! document where the host's policy lets them.

use super::{Changes, Kind, Op};
use crate::error::{Error, Result};
use crate::model::{Author, Content, DocState, Document, ThreadId};
use crate::policy::Policy;
use crate::readiness::Readiness;
use crate::result::{DoneChoice, DoneEdit, DoneOp};

/// A done document takes only `seen` and `reopen`, and with [`Policy::person_edits_done`] the
/// person's edits, choices, own answers, questions and replies.
pub(super) fn check_state(doc: &Document, op: &Op, policy: &Policy) -> Result<()> {
    if !doc.done() {
        return Ok(());
    }
    match op.kind {
        Kind::Seen { .. } | Kind::Reopen => Ok(()),
        Kind::Done { .. } => Err(Error::refused("done.already", "the document is done already")),
        _ if !policy.person_edits_done => Err(Error::refused("done", "the document is done; reopen it first")),
        _ if op.by == Author::Person && Target::of(&op.kind).is_some() => Ok(()),
        _ => Err(Error::refused(
            "done",
            "the document is done: only the person changes it, by an edit, a choice, an own answer, a question or a reply",
        )),
    }
}

/// What an op on a done document changes, read before the op is applied.
pub(super) enum Target {
    Block(DoneOp, String),
    /// A new thread, the last one after the op.
    Ask,
    Reply(ThreadId),
}

impl Target {
    pub(super) fn of(kind: &Kind) -> Option<Target> {
        Some(match kind.plain() {
            Kind::Edit { block, .. } => Target::Block(DoneOp::Edit, block.clone()),
            Kind::Pick { block, .. } => Target::Block(DoneOp::Pick, block.clone()),
            Kind::Own { block, .. } => Target::Block(DoneOp::Own, block.clone()),
            Kind::Ask { .. } | Kind::AskPart { .. } => Target::Ask,
            Kind::Reply { thread, .. } => Target::Reply(thread.clone()),
            _ => return None,
        })
    }

    /// The op left the block's words and its answer as they were.
    pub(super) fn same(&self, before: &Document, after: &Document) -> bool {
        match self {
            Target::Block(_, id) => before.block(id).map(|b| &b.content) == after.block(id).map(|b| &b.content),
            _ => false,
        }
    }
}

impl Changes {
    /// Done, only when nothing holds the document.
    pub(super) fn done(&mut self, at: i64, policy: &Policy) -> Result<()> {
        let r = Readiness::of(&self.document, policy);
        if !r.ready() {
            return Err(Error::refused("not_ready", format!("not ready: {}", r.describe())));
        }
        self.document.meta.state = DocState::Done;
        self.document.meta.done_at = Some(at);
        Ok(())
    }

    pub(super) fn reopen(&mut self) -> Result<()> {
        if !self.document.done() {
            return Err(Error::refused("open", "the document is not done"));
        }
        self.document.meta.state = DocState::Open;
        self.document.meta.done_at = None;
        Ok(())
    }

    /// The record of a change of the done document `before` by the person.
    pub(super) fn record(&mut self, target: &Target, before: &Document) {
        let after = &self.document;
        let edit = |op, block: &str, new| DoneEdit {
            revision: after.revision,
            by: Author::Person,
            op,
            block: block.to_owned(),
            thread: None,
            message: None,
            old: None,
            new,
            old_choice: None,
            new_choice: None,
        };
        let choice = |c: &Content| c.decision().map(DoneChoice::of);
        let said = |op, thread: Option<&crate::model::Thread>| {
            let (t, m) = thread.and_then(|t| Some((t, t.messages.last()?)))?;
            Some(DoneEdit {
                thread: Some(t.id.clone()),
                message: Some(m.id.clone()),
                ..edit(op, t.block(), m.text.clone())
            })
        };
        self.done_edit = match target {
            Target::Block(op, id) => before.block(id).zip(after.block(id)).map(|(was, now)| DoneEdit {
                old: Some(was.text()),
                old_choice: choice(&was.content),
                new_choice: choice(&now.content),
                ..edit(*op, id, now.text())
            }),
            Target::Ask => said(DoneOp::Ask, after.threads.last()),
            Target::Reply(id) => said(DoneOp::Reply, after.thread(id)),
        };
    }
}
