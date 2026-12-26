//! CM's Draft operations on folio-core (cm-model's draft_apply.rs and draft_accept.rs).
//! Each CM op is one folio op; what stays CM's is done here: block versions and the
//! Analyst's stale base, the planned Ticket, auto-accept, the question that reopens a Draft.

use folio_core::{
    Author, Changes, CharRange, Content, ContentVersion, DocState, DoneHistory, Kind, MessageKind, NewBlock, Op,
    Policy, Readiness, apply,
};

use crate::convert::{content, section, thread_id, tldr};
use crate::wire::{self, AnalystOp, PersonOp};
use crate::{CmDraft, CmError, KeptPlan, Lifecycle, POLICY};

fn new_block(b: &wire::NewBlock) -> NewBlock {
    NewBlock {
        id: b.id.clone(),
        section: Some(section(b.section)),
        heading: None,
        attrs: Default::default(),
        depends_on: b.depends_on.clone(),
        content: content(&b.content),
    }
}

impl<P: KeptPlan + Clone> CmDraft<P> {
    /// Applies a folio op and keeps CM's parts in step: block versions grow with every
    /// change of a block, and a change of the text drops the planned Ticket. The history of an
    /// accepted Draft begins only where the person may change it, and ends when it is open again.
    fn run(&mut self, op: Op, policy: &Policy) -> Result<Changes, CmError> {
        let c = apply(&self.document, op, policy)?;
        if policy.person_edits_done || !c.document.done() {
            self.done_history = DoneHistory::after(self.done_history.as_ref(), &self.document, &c);
        }
        for id in &c.removed {
            self.block_versions.remove(id);
        }
        for id in &c.added {
            self.block_versions.insert(id.clone(), 1);
        }
        for id in &c.touched {
            *self.block_versions.entry(id.clone()).or_insert(0) += 1;
        }
        if c.text_changed {
            self.plan = None;
        }
        self.document = c.document.clone();
        Ok(c)
    }

    /// An op of the person: it always applies to the current text. An accepted Draft takes only
    /// `seen`.
    pub fn apply_person(&mut self, op: &PersonOp) -> Result<(), CmError> {
        self.apply_person_on(op, None, &POLICY).map(drop)
    }

    /// An op of the person by the host's rules: [`POLICY`], or [`DONE_EDITS_POLICY`] where the
    /// person may change an accepted Draft. `base`: the version of the block the window made the
    /// op on; a pick, an own answer or an edit is refused when the block moved on. The host saves
    /// the Draft, its [`CmDraft::done_history`] too, unless the change was a no-op.
    ///
    /// [`DONE_EDITS_POLICY`]: crate::DONE_EDITS_POLICY
    pub fn apply_person_on(
        &mut self,
        op: &PersonOp,
        base: Option<ContentVersion>,
        policy: &Policy,
    ) -> Result<Changes, CmError> {
        let kind = match op.clone() {
            PersonOp::Pick { block, option } => Kind::Pick { block, option, base },
            PersonOp::Own { block, text } => Kind::Own { block, text, base },
            PersonOp::Edit { block, text } => Kind::Edit { block, text, base },
            PersonOp::Add {
                id,
                section: s,
                after,
                text,
            } => Kind::Add {
                after,
                block: new_block(&wire::NewBlock {
                    id,
                    section: s,
                    depends_on: Vec::new(),
                    content: wire::BlockContent::Text { text },
                }),
            },
            PersonOp::Comment {
                block,
                start,
                end,
                text,
            } => Kind::Ask {
                thread: None,
                block,
                range: Some(CharRange { start, end }),
                text,
                kind: MessageKind::Question,
            },
            PersonOp::Reply { comment, text } => Kind::Reply {
                thread: thread_id(comment).map_err(|_| CmError::no_comment(comment))?,
                text,
                kind: MessageKind::Question,
            },
            PersonOp::Seen { blocks } => Kind::Seen { blocks },
        };
        self.run(Op::person(kind), policy)
    }

    /// An op of the Analyst; a revise on a stale block version is refused.
    pub fn apply_analyst(&mut self, op: &AnalystOp<P>) -> Result<(), CmError> {
        if self.accepted() {
            return Err(CmError::accepted());
        }
        let kind = match op {
            AnalystOp::Write { tldr: t, blocks } => Kind::Write {
                tldr: tldr(t),
                blocks: blocks.iter().map(new_block).collect(),
            },
            AnalystOp::Revise {
                block,
                base,
                content: c,
                depends_on,
            } => {
                let b = self
                    .document
                    .block(block)
                    .ok_or_else(|| CmError::new("draft.no_block", format!("block {block} does not exist")))?;
                let now = self.block_version(block);
                if now != *base {
                    return Err(CmError::new(
                        "draft.stale",
                        format!("block {block} moved on to version {now}; redo on the new text"),
                    ));
                }
                Kind::Revise {
                    block: block.clone(),
                    base: b.content_version(),
                    content: content(c),
                    depends_on: depends_on.clone(),
                    heading: None,
                }
            }
            AnalystOp::Add { after, block } => Kind::Add {
                after: after.clone(),
                block: new_block(block),
            },
            AnalystOp::Tldr { tldr: t } => Kind::Tldr { tldr: tldr(t) },
            AnalystOp::Answer { comment, text } => Kind::Answer {
                thread: thread_id(*comment).map_err(|_| CmError::no_comment(*comment))?,
                to: None,
                text: text.clone(),
            },
            AnalystOp::Plan { plan } => return self.keep_plan(plan),
        };
        self.run(Op::agent(kind), &POLICY).map(drop)
    }

    /// Keeps the one Ticket the Draft plans; a plan sent after a text change keeps it.
    fn keep_plan(&mut self, plan: &P) -> Result<(), CmError> {
        if !plan.fits_draft() {
            return Err(CmError::new(
                "draft.plan",
                "a Draft keeps only one Ticket that is not large; plan a split or a large Ticket after Accept",
            ));
        }
        self.plan = Some(plan.clone());
        self.document.revision += 1;
        Ok(())
    }

    /// What still holds the Draft, as CM reports it.
    pub fn readiness(&self) -> wire::Readiness {
        let r = Readiness::of(&self.document, &POLICY);
        wire::Readiness {
            waiting: r.waiting,
            rewriting: r.rewriting,
            open_comments: r.open_threads.iter().map(|t| t.number()).collect(),
            empty: r.empty,
        }
    }

    /// Some decision waits for the person: a Waiting for you item.
    pub fn waits_for_person(&self) -> bool {
        !self.readiness().waiting.is_empty()
    }

    /// The person's Accept: only when nothing holds the Draft.
    pub fn accept(&mut self, at: i64) -> Result<(), CmError> {
        self.accept_as(at, false)
    }

    /// Accepts by itself when nothing holds it and no decision ever needed the person.
    pub fn try_auto_accept(&mut self, at: i64) -> bool {
        let needed_person = self
            .document
            .blocks
            .iter()
            .any(|b| b.content.decision().is_some_and(|d| d.waits.is_some()));
        !needed_person && self.accept_as(at, true).is_ok()
    }

    fn accept_as(&mut self, at: i64, auto: bool) -> Result<(), CmError> {
        if self.accepted() {
            return Err(CmError::new("draft.accepted", "the Draft is already accepted"));
        }
        let r = self.readiness();
        if !r.ready() {
            return Err(CmError::new(
                "draft.not_ready",
                format!(
                    "waiting {:?}, rewriting {:?}, open comments {:?}, empty {}",
                    r.waiting, r.rewriting, r.open_comments, r.empty
                ),
            ));
        }
        let by = if auto { Author::Daemon } else { Author::Person };
        let done = Op {
            by,
            kind: Kind::Done { at },
        };
        self.run(done, &POLICY)?;
        self.lifecycle = Lifecycle { auto, undo_until: None };
        Ok(())
    }

    /// A return to a Draft that a stored log has. CM once made them; nothing makes a new one, and
    /// only [`crate::replay`] plays the old ones.
    pub(crate) fn replay_return(&mut self) -> Result<(), CmError> {
        self.run(Op::daemon(Kind::Reopen), &POLICY)?;
        self.lifecycle = Lifecycle::default();
        self.plan = None;
        Ok(())
    }

    /// The Analyst cannot pick a meaning of the accepted Spec (CM decision 531): the Spec
    /// goes back to a Draft with one decision that waits for the person with no
    /// recommendation. Only before Tickets; one step, as the Analyst's `add`.
    pub fn reopen_for_question(
        &mut self,
        has_tickets: bool,
        after: Option<&str>,
        block: &wire::NewBlock,
    ) -> Result<(), CmError> {
        if !self.accepted() {
            return Err(CmError::new("draft.open", "the Draft is not accepted"));
        }
        if has_tickets {
            return Err(CmError::new(
                "draft.reopen.tickets",
                "Tickets are already made from this Spec",
            ));
        }
        let asks = matches!(&block.content, wire::BlockContent::Decision(d)
            if d.waits == Some(wire::WaitReason::NoRecommendation) && d.waiting());
        if !asks {
            return Err(CmError::new(
                "draft.accepted",
                "the Draft is accepted: only one decision with waits = no_recommendation reopens it",
            ));
        }
        let mut open = self.clone();
        open.document.meta.state = DocState::Open;
        open.document.meta.done_at = None;
        open.lifecycle = Lifecycle::default();
        open.apply_analyst(&AnalystOp::Add {
            after: after.map(str::to_string),
            block: block.clone(),
        })?;
        *self = open;
        Ok(())
    }

    /// Puts an open Draft back to accepted at `at` with no rewrite marks
    /// (the r191 repair). False when it is accepted already.
    pub fn repair_accepted(&mut self, at: i64) -> bool {
        if self.accepted() {
            return false;
        }
        for b in &mut self.document.blocks {
            b.rewrite = false;
        }
        self.document.meta.state = DocState::Done;
        self.document.meta.done_at = Some(at);
        self.lifecycle = Lifecycle::default();
        self.document.revision += 1;
        true
    }

    /// The words of a block as CM reads them.
    pub fn block_text(&self, id: &str) -> Option<String> {
        self.document.block(id).map(|b| match &b.content {
            Content::Text { text } => text.clone(),
            Content::Decision(d) => d.text(),
        })
    }
}
