//! The outcome the agent gets at Done (SPEC intro, §1): chosen options, accepted and
//! rejected suggestions, open threads, the person's instructions with what came of them, and
//! the text. CM builds its Spec from it.

use serde::{Deserialize, Serialize};

use crate::model::{
    Activation, Author, Decision, DocState, Document, InstructionState, Message, MessageId, OptionId, Part, Report,
    Section, Selected, SuggestionId, SuggestionStatus, Thread, ThreadId, Tldr,
};
use crate::ops::Changes;

/// What a decision came to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Choice {
    /// The option with this index and label.
    Option { index: usize, label: String },
    /// The person's own answer.
    Own,
    /// Nothing is chosen.
    None,
}

impl Choice {
    pub fn of(d: &Decision) -> Choice {
        match (&d.own, d.chosen.and_then(|i| d.options.get(i).map(|o| (i, o)))) {
            (Some(_), _) => Choice::Own,
            (None, Some((index, o))) => Choice::Option {
                index,
                label: o.label.clone(),
            },
            (None, None) => Choice::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionOutcome {
    pub block: String,
    pub question: String,
    pub choice: Choice,
    /// The words the choice puts into the text.
    pub answer: String,
    pub decided_by: Author,
    pub product: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockOutcome {
    pub id: String,
    pub section: Option<Section>,
    pub heading: Option<String>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuggestionOutcome {
    pub id: SuggestionId,
    pub thread: ThreadId,
    pub block: String,
    pub text: String,
    pub status: SuggestionStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadOutcome {
    pub id: ThreadId,
    pub block: String,
    pub quote: String,
    /// The part of a decision the quote is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    /// All the words the person selected for it, when they are more than the quote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<Selected>,
    /// The question that waits for an answer.
    pub question: String,
}

/// An activation of an instruction that ended before the current one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PastActivation {
    pub activation: u32,
    pub state: InstructionState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
}

/// An instruction of the person, of an open or a closed thread: one entry for a message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstructionOutcome {
    pub message: MessageId,
    pub thread: ThreadId,
    pub block: String,
    pub quote: String,
    /// The part of a decision the quote is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    /// All the words the person selected for it, when they are more than the quote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<Selected>,
    /// The person's words.
    pub text: String,
    pub state: InstructionState,
    /// Work the agent still has to do: the state is `open`.
    pub remaining: bool,
    /// The number of the current activation.
    pub activation: u32,
    /// The agent's report on it; a withdrawn one keeps the report made before that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    /// What came of the earlier activations, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<PastActivation>,
}

/// A message with no kind that nothing of the agent follows ([`Thread::inherited`]): it may
/// be an instruction, so it is work that remains until the agent looked at it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InheritedOutcome {
    pub message: MessageId,
    pub thread: ThreadId,
    pub block: String,
    pub quote: String,
    /// The part of a decision the quote is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    /// All the words the person selected for it, when they are more than the quote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<Selected>,
    pub text: String,
    /// Always true.
    pub remaining: bool,
}

/// The immutable outcome of a document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub revision: u64,
    pub title: Option<String>,
    pub state: DocState,
    pub done_at: Option<i64>,
    pub tldr: Tldr,
    pub blocks: Vec<BlockOutcome>,
    pub decisions: Vec<DecisionOutcome>,
    /// Every suggestion with its status.
    pub suggestions: Vec<SuggestionOutcome>,
    /// Threads that still wait for an answer.
    pub open_threads: Vec<ThreadOutcome>,
    /// Every instruction with its state, also of closed threads and withdrawn ones.
    #[serde(default)]
    pub instructions: Vec<InstructionOutcome>,
    /// Messages older than the kinds that may ask for work.
    #[serde(default)]
    pub inherited: Vec<InheritedOutcome>,
}

fn instruction(t: &Thread, m: &Message) -> Option<InstructionOutcome> {
    let (current, earlier) = m.activations.split_last()?;
    let past = |(i, a): (usize, &Activation)| PastActivation {
        activation: i as u32 + 1,
        state: a.state(),
        report: a.report.clone(),
    };
    Some(InstructionOutcome {
        message: m.id.clone(),
        thread: t.id.clone(),
        block: t.block().to_string(),
        quote: t.anchor.quote.clone(),
        part: t.anchor.part.clone(),
        selected: m.selected.clone(),
        text: m.text.clone(),
        state: current.state(),
        remaining: current.state() == InstructionState::Open,
        activation: m.activations.len() as u32,
        report: current.report.clone(),
        history: earlier.iter().enumerate().map(past).collect(),
    })
}

impl Outcome {
    pub fn of(doc: &Document) -> Outcome {
        let decisions = doc
            .blocks
            .iter()
            .filter_map(|b| {
                let d = b.content.decision()?;
                Some(DecisionOutcome {
                    block: b.id.clone(),
                    question: d.question.clone(),
                    choice: Choice::of(d),
                    answer: d.text(),
                    decided_by: d.decided_by,
                    product: d.product,
                })
            })
            .collect();
        let suggestions = doc
            .threads
            .iter()
            .flat_map(|t| {
                t.suggestions.iter().map(|s| SuggestionOutcome {
                    id: s.id.clone(),
                    thread: t.id.clone(),
                    block: t.block().to_string(),
                    text: s.text.clone(),
                    status: s.status,
                })
            })
            .collect();
        let open_threads = doc
            .open_threads()
            .map(|t| ThreadOutcome {
                id: t.id.clone(),
                block: t.block().to_string(),
                quote: t.anchor.quote.clone(),
                part: t.anchor.part.clone(),
                selected: t.waiting_question().and_then(|m| m.selected.clone()),
                question: t.waiting_question().map(|m| m.text.clone()).unwrap_or_default(),
            })
            .collect();
        let instructions = doc
            .threads
            .iter()
            .flat_map(|t| t.messages.iter().filter_map(|m| instruction(t, m)))
            .collect();
        let inherited = doc
            .threads
            .iter()
            .flat_map(|t| {
                t.inherited().map(|m| InheritedOutcome {
                    message: m.id.clone(),
                    thread: t.id.clone(),
                    block: t.block().to_string(),
                    quote: t.anchor.quote.clone(),
                    part: t.anchor.part.clone(),
                    selected: m.selected.clone(),
                    text: m.text.clone(),
                    remaining: true,
                })
            })
            .collect();
        Outcome {
            revision: doc.revision,
            title: doc.meta.title.clone(),
            state: doc.meta.state,
            done_at: doc.meta.done_at,
            tldr: doc.tldr.clone(),
            blocks: doc
                .blocks
                .iter()
                .map(|b| BlockOutcome {
                    id: b.id.clone(),
                    section: b.section,
                    heading: b.heading.clone(),
                    text: b.text(),
                })
                .collect(),
            decisions,
            suggestions,
            open_threads,
            instructions,
            inherited,
        }
    }
}

impl Outcome {
    /// How many instructions and inherited messages remain as work.
    pub fn remaining(&self) -> usize {
        self.instructions.iter().filter(|i| i.remaining).count() + self.inherited.len()
    }
}

impl Document {
    /// The open instructions of every thread, closed ones too.
    pub fn open_instructions(&self) -> impl Iterator<Item = (&Thread, &Message)> {
        self.threads
            .iter()
            .flat_map(|t| t.open_instructions().map(move |m| (t, m)))
    }

    pub fn outcome(&self) -> Outcome {
        Outcome::of(self)
    }
}

/// What the person did to a done document ([`crate::Policy::person_edits_done`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoneOp {
    Edit,
    Pick,
    Own,
    /// A question on words of a block, or of a part of a decision.
    Ask,
    Reply,
}

/// The answer of a decision before or after a change: which one it is, and whose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoneChoice {
    #[serde(flatten)]
    pub choice: Choice,
    /// The persistent id of the chosen option, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<OptionId>,
    pub decided_by: Author,
}

impl DoneChoice {
    pub(crate) fn of(d: &Decision) -> DoneChoice {
        let option = d.chosen.filter(|_| d.own.is_none()).and_then(|i| d.options.get(i));
        DoneChoice {
            choice: Choice::of(d),
            option: option.and_then(|o| o.id.clone()),
            decided_by: d.decided_by,
        }
    }
}

/// One change of a done document: `apply` makes it for each op that changed something.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoneEdit {
    /// The document's revision after the change.
    pub revision: u64,
    pub by: Author,
    pub op: DoneOp,
    /// The block it changed, or the one its thread is on.
    pub block: String,
    /// Of a question or a reply: its thread and its message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<ThreadId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<MessageId>,
    /// The words before: of the block, or of the decision's answer. A new message has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<String>,
    /// The words after, or those of the message.
    pub new: String,
    /// Of a decision: its answer before and after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_choice: Option<DoneChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_choice: Option<DoneChoice>,
}

/// A done document's outcome as it was at Done, and every change since, the oldest first. The
/// host saves it together with the document; nothing is ever taken out of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoneHistory {
    pub outcome: Outcome,
    #[serde(default)]
    pub edits: Vec<DoneEdit>,
}

impl DoneHistory {
    /// The history of a done document that nobody changed since; an open one has none.
    pub fn start(doc: &Document) -> Option<DoneHistory> {
        doc.done().then(|| DoneHistory {
            outcome: Outcome::of(doc),
            edits: Vec::new(),
        })
    }

    /// What the host saves with `changes`, the result of an op on `before`; `history` is what it
    /// saved last. A document done before its host kept a history starts one here. A document
    /// opened again has none: the next Done has an outcome of its own.
    pub fn after(history: Option<&DoneHistory>, before: &Document, changes: &Changes) -> Option<DoneHistory> {
        if !changes.document.done() {
            return None;
        }
        if !before.done() {
            return DoneHistory::start(&changes.document);
        }
        let mut now = history.cloned().or_else(|| DoneHistory::start(before))?;
        now.edits.extend(changes.done_edit.clone());
        Some(now)
    }
}
