//! Operations (SPEC §2, §4; CM decisions 45, 165). `apply` is pure: it takes a document
//! and returns the changed copy, or refuses and changes nothing. Every op carries its
//! precondition: a block's content version, a message it answers, a suggestion's base.
//! The person's ops with no base always apply to the current text (CM's rule).

mod action;
mod blocks;
mod decisions;
mod history;
mod instructions;
mod life;
mod parts;
mod preview;
mod threads;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::model::{
    Attrs, Author, Content, ContentVersion, Document, MessageId, MessageKind, Passage, Report, Section, Selected,
    SuggestionId, ThreadId, Tldr,
};
use crate::policy::Policy;
use crate::result::DoneEdit;

pub use action::Action;
pub use parts::PartRange;
pub use preview::{Over, Revert, Stopped, preview};

/// A block to add.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewBlock {
    /// Stable id; the writer picks it (`p1`, `goal`, …).
    pub id: String,
    #[serde(default)]
    pub section: Option<Section>,
    #[serde(default)]
    pub heading: Option<String>,
    #[serde(default, skip_serializing_if = "Attrs::is_empty")]
    pub attrs: Attrs,
    #[serde(default)]
    pub depends_on: Vec<String>,
    pub content: Content,
}

/// Characters `start..end` of a block's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharRange {
    pub start: usize,
    pub end: usize,
}

/// What an op does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Kind {
    /// The agent writes the whole document. Before the agent started, the person's
    /// blocks stay and the agent's go to the end of their sections; after that it is
    /// refused once the person added or changed a block, else it replaces all blocks.
    Write {
        tldr: Tldr,
        blocks: Vec<NewBlock>,
    },
    /// The agent rewrites one block made on version `base`.
    Revise {
        block: String,
        base: ContentVersion,
        content: Content,
        #[serde(default)]
        depends_on: Option<Vec<String>>,
        #[serde(default)]
        heading: Option<String>,
    },
    /// Adds a block after `after` (at the end of its section when `None`).
    Add {
        #[serde(default)]
        after: Option<String>,
        block: NewBlock,
    },
    /// Takes out one block read at version `base`. Refused while a thread is on it or another
    /// block depends on it, and to anyone but the person once the person decided it.
    Remove {
        block: String,
        base: ContentVersion,
    },
    /// The person rewrites a text block, or the own answer of a decision.
    Edit {
        block: String,
        #[serde(default)]
        base: Option<ContentVersion>,
        text: String,
    },
    /// Picks an option; code puts its text in.
    Pick {
        block: String,
        option: usize,
        #[serde(default)]
        base: Option<ContentVersion>,
    },
    /// The person writes an own answer to a decision.
    Own {
        block: String,
        text: String,
        #[serde(default)]
        base: Option<ContentVersion>,
    },
    /// Replaces the TL;DR.
    Tldr {
        tldr: Tldr,
    },
    /// Marks blocks seen; all blocks when the list is empty.
    Seen {
        #[serde(default)]
        blocks: Vec<String>,
    },
    /// The person asks about some words of a block (the whole block with no range).
    Ask {
        #[serde(default)]
        thread: Option<ThreadId>,
        block: String,
        #[serde(default)]
        range: Option<CharRange>,
        text: String,
        /// A question unless the person says that it is an instruction.
        #[serde(default)]
        kind: MessageKind,
    },
    /// The person asks about some words of one part of a decision. Refused when the words
    /// they picked are not there any more; never put on another part.
    AskPart {
        #[serde(default)]
        thread: Option<ThreadId>,
        block: String,
        words: PartRange,
        text: String,
        /// As in [`Kind::Ask`].
        #[serde(default)]
        kind: MessageKind,
    },
    /// The person goes on talking in a thread.
    Reply {
        thread: ThreadId,
        text: String,
        #[serde(default)]
        kind: MessageKind,
    },
    /// The person says `say`, an `Ask`, an `AskPart` or a `Reply`, about the words `selected`,
    /// which the anchor alone cannot hold. The anchor stays what `say` makes it: for words of
    /// several blocks, the ones in the first block.
    Quoting {
        selected: Selected,
        say: Box<Kind>,
    },
    /// The agent answers; with `to`, that question, and a repeat is a no-op.
    Answer {
        thread: ThreadId,
        #[serde(default)]
        to: Option<MessageId>,
        text: String,
    },
    /// The person says what their own message asks for, in an open or a closed thread. An
    /// instruction made a question is withdrawn; a message made an instruction again is a new
    /// activation. The kind it has already changes nothing.
    SetKind {
        message: MessageId,
        kind: MessageKind,
    },
    /// The agent says what came of an instruction, in an open or a closed thread. Made on its
    /// current `activation`; the same report again is a no-op.
    Report {
        message: MessageId,
        activation: u32,
        report: Report,
    },
    /// The agent suggests a new text for the thread's words.
    Suggest {
        thread: ThreadId,
        #[serde(default)]
        id: Option<SuggestionId>,
        #[serde(default)]
        to: Option<MessageId>,
        base: ContentVersion,
        text: String,
    },
    /// The person accepts a suggestion made on `base`.
    Accept {
        suggestion: SuggestionId,
        base: ContentVersion,
    },
    /// The person rejects a suggestion.
    Reject {
        suggestion: SuggestionId,
    },
    CloseThread {
        thread: ThreadId,
    },
    ReopenThread {
        thread: ThreadId,
    },
    /// Points a thread at other words of its block (the whole block with no range), or of
    /// `block`. With `base` the words were picked in that version of the block: refused when
    /// it changed since. Suggestions made for another block go stale for good.
    Reanchor {
        thread: ThreadId,
        #[serde(default)]
        range: Option<CharRange>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base: Option<ContentVersion>,
    },
    /// Points a thread at words of one part of its decision, or of the decision `block`.
    ReanchorPart {
        thread: ThreadId,
        words: PartRange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<String>,
    },
    /// Done (CM: Accept), when nothing holds the document. Then only `Seen`, `Reopen` and, where
    /// the policy lets the person change a done document, `Edit`, `Pick`, `Own`, `Ask`, `AskPart`
    /// and `Reply` of the person are taken.
    Done {
        at: i64,
    },
    /// Back to open after Done.
    Reopen,
    /// The agent has nothing more to rewrite for the choice of `decision`: `blocks`, which
    /// depend on it, lose their `rewrite` mark; their words and author stay.
    Settle {
        decision: String,
        blocks: Vec<String>,
    },
    /// The person puts back an earlier version of a block's heading and words, read at `base`.
    /// Its id, place, `depends_on` and threads stay. An answer that changes with it, or whose
    /// question does, is not confirmed.
    Restore {
        block: String,
        base: ContentVersion,
        words: Passage,
        /// The host's number of that version.
        version: u64,
        /// Blocks it depends on that changed since that version was written: it must be
        /// rewritten for them.
        #[serde(default)]
        stale: Vec<String>,
    },
    /// The person takes back an action of theirs, and nothing that came after it. Refused when
    /// a later change lies over it.
    Undo {
        action: Box<Action>,
        /// Blocks that need no rewrite then, the changed one too where the action itself asked for
        /// it; the host knows what else asks for one.
        #[serde(default)]
        settled: Vec<String>,
    },
}

impl Kind {
    /// The op itself: what a [`Kind::Quoting`] says, else this one.
    pub fn plain(&self) -> &Kind {
        match self {
            Kind::Quoting { say, .. } => say.plain(),
            other => other,
        }
    }
}

/// An op with its author.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Op {
    pub by: Author,
    #[serde(flatten)]
    pub kind: Kind,
}

impl Op {
    pub fn person(kind: Kind) -> Op {
        Op {
            by: Author::Person,
            kind,
        }
    }

    pub fn agent(kind: Kind) -> Op {
        Op {
            by: Author::Agent,
            kind,
        }
    }

    pub fn daemon(kind: Kind) -> Op {
        Op {
            by: Author::Daemon,
            kind,
        }
    }
}

/// The result of an applied op: the new document and what changed in it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Changes {
    pub document: Document,
    /// Blocks the op changed itself (CM: their version grows).
    pub touched: Vec<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// Blocks newly marked `rewrite` because a choice they depend on changed.
    pub marked_rewrite: Vec<String>,
    /// The words of the document changed (CM: the planned Ticket goes).
    pub text_changed: bool,
    /// A repeat that changed nothing; the revision did not grow.
    pub noop: bool,
    /// The person changed a done document: the record for the host's
    /// [`DoneHistory`](crate::DoneHistory).
    pub done_edit: Option<DoneEdit>,
}

/// Applies `op` to a copy of `doc`.
pub fn apply(doc: &Document, op: Op, policy: &Policy) -> Result<Changes> {
    check_rights(&op, policy)?;
    life::check_state(doc, &op, policy)?;
    let target = doc.done().then(|| life::Target::of(&op.kind)).flatten();
    let mut c = Changes {
        document: doc.clone(),
        ..Changes::default()
    };
    let by = op.by;
    match op.kind {
        Kind::Write { tldr, blocks } => c.write(tldr, blocks, policy)?,
        Kind::Revise {
            block,
            base,
            content,
            depends_on,
            heading,
        } => c.revise(&block, base, content, depends_on, heading, policy)?,
        Kind::Add { after, block } => {
            c.insert(after.as_deref(), block, by, policy)?;
            c.text_changed = true;
        }
        Kind::Remove { block, base } => c.remove(&block, base, by)?,
        Kind::Edit { block, base, text } => c.edit(&block, base, text)?,
        Kind::Pick { block, option, base } => c.pick(&block, option, base, by)?,
        Kind::Own { block, text, base } => c.own(&block, text, base)?,
        Kind::Tldr { tldr } => {
            c.document.tldr = tldr;
            c.text_changed = true;
        }
        Kind::Seen { blocks } => c.seen(&blocks),
        say @ (Kind::Ask { .. } | Kind::AskPart { .. } | Kind::Reply { .. }) => c.say(say)?,
        Kind::Quoting { selected, say } => c.quoting(selected, *say)?,
        Kind::Answer { thread, to, text } => c.answer(&thread, to, text)?,
        Kind::SetKind { message, kind } => c.set_kind(&message, kind)?,
        Kind::Report {
            message,
            activation,
            report,
        } => c.report(&message, activation, report)?,
        Kind::Suggest {
            thread,
            id,
            to,
            base,
            text,
        } => c.suggest(&thread, id, to, base, text)?,
        Kind::Accept { suggestion, base } => c.accept(&suggestion, base)?,
        Kind::Reject { suggestion } => c.reject(&suggestion)?,
        Kind::CloseThread { thread } => c.set_thread_state(&thread, true)?,
        Kind::ReopenThread { thread } => c.set_thread_state(&thread, false)?,
        Kind::Reanchor {
            thread,
            range,
            block,
            base,
        } => c.reanchor(&thread, block, |c, block| {
            c.block_at(block, base)?;
            c.anchor(block, range)
        })?,
        Kind::ReanchorPart { thread, words, block } => {
            c.reanchor(&thread, block, |c, block| c.part_anchor(block, &words))?
        }
        Kind::Done { at } => c.done(at, policy)?,
        Kind::Reopen => c.reopen()?,
        Kind::Settle { decision, blocks } => c.settle(&decision, &blocks)?,
        Kind::Restore {
            block,
            base,
            words,
            stale,
            ..
        } => c.restore(&block, base, &words, &stale, policy)?,
        Kind::Undo { action, settled } => c.undo(&action, &settled)?,
    }
    if target.as_ref().is_some_and(|t| t.same(doc, &c.document)) {
        return Ok(Changes {
            document: doc.clone(),
            noop: true,
            ..Changes::default()
        });
    }
    c.finish();
    if let Some(t) = target {
        c.record(&t, doc);
    }
    Ok(c)
}

/// Who may do what (CM decision 45 and the Analyst's rights).
fn check_rights(op: &Op, policy: &Policy) -> Result<()> {
    use Kind::*;
    let ok = match op.by {
        Author::Person => !matches!(
            op.kind,
            Write { .. } | Revise { .. } | Tldr { .. } | Answer { .. } | Suggest { .. } | Settle { .. } | Report { .. }
        ),
        Author::Agent => match op.kind {
            Done { .. } => policy.agent_may_finish,
            Write { .. } | Revise { .. } | Add { .. } | Remove { .. } => true,
            Pick { .. } | Tldr { .. } | Answer { .. } | Suggest { .. } => true,
            CloseThread { .. } | ReopenThread { .. } | Reanchor { .. } | ReanchorPart { .. } => true,
            Settle { .. } | Report { .. } => true,
            _ => false,
        },
        Author::Daemon => matches!(op.kind, Done { .. } | Reopen),
    };
    if ok {
        Ok(())
    } else {
        Err(Error::refused(
            "rights",
            format!("{:?} may not do this", op.by).to_lowercase(),
        ))
    }
}

impl Changes {
    /// Proposed suggestions whose block moved on go stale; the revision grows.
    fn finish(&mut self) {
        if self.noop {
            return;
        }
        let versions: Vec<(String, ContentVersion)> = self
            .document
            .blocks
            .iter()
            .map(|b| (b.id.clone(), b.content_version()))
            .collect();
        for t in &mut self.document.threads {
            let now = versions.iter().find(|(id, _)| id == t.block()).map(|(_, v)| *v);
            for s in &mut t.suggestions {
                if now != Some(s.base) {
                    s.expire();
                }
            }
        }
        self.document.revision += 1;
    }
}
