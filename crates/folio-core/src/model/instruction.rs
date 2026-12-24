//! What a message of the person asks for (SPEC §2): a question wants an answer, an
//! instruction wants work. The work is kept with the message, apart from the thread: closing
//! a thread, an answer or a suggestion says nothing about it.

use serde::{Deserialize, Serialize};

use super::{Author, Message, Thread};

/// The kind the person gave a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// It waits for an answer.
    #[default]
    Question,
    /// It waits for work: only the agent's [`Report`] or the person's withdrawal ends it.
    Instruction,
}

/// What the agent says came of an instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportOutcome {
    /// It did the work; the text says what changed.
    Completed,
    /// It did not; the text says why.
    NotPerformed,
}

/// The agent's report on one activation; the text is never blank.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub outcome: ReportOutcome,
    pub text: String,
}

/// Where an activation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstructionState {
    /// Work that remains.
    Open,
    Completed,
    NotPerformed,
    /// The person took it back, before or after a report.
    Withdrawn,
}

/// One time the message was made an instruction. A message made one again after a withdrawal
/// gets a new activation; the earlier ones stay as they ended.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Activation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    /// The person took it back; a report made before that stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub withdrawn: bool,
}

impl Activation {
    pub fn state(&self) -> InstructionState {
        match (&self.report, self.withdrawn) {
            (_, true) => InstructionState::Withdrawn,
            (None, false) => InstructionState::Open,
            (Some(r), false) => match r.outcome {
                ReportOutcome::Completed => InstructionState::Completed,
                ReportOutcome::NotPerformed => InstructionState::NotPerformed,
            },
        }
    }

    /// Nothing `old` says is gone from this one.
    fn keeps(&self, old: &Activation) -> bool {
        (old.report.is_none() || old.report == self.report) && (self.withdrawn || !old.withdrawn)
    }
}

impl Message {
    /// The number of the current activation, from 1: the precondition of a report. `None`
    /// for a message that never was an instruction.
    pub fn activation(&self) -> Option<u32> {
        (!self.activations.is_empty()).then_some(self.activations.len() as u32)
    }

    /// The state of the current activation; a question that was an instruction is withdrawn.
    pub fn instruction_state(&self) -> Option<InstructionState> {
        self.activations.last().map(Activation::state)
    }

    /// An instruction nobody reported on or took back: remaining work.
    pub fn open_instruction(&self) -> bool {
        self.instruction_state() == Some(InstructionState::Open)
    }

    /// A message of the person with no kind: from a file older than the kinds, or typed by
    /// hand. folio does not guess what it asks for.
    pub fn legacy(&self) -> bool {
        self.author == Author::Person && self.kind.is_none()
    }

    /// The kind and the history here still say all that `old` said: nothing of the
    /// instruction was lost on the way.
    pub fn keeps_history_of(&self, old: &Message) -> bool {
        (old.kind.is_none() || self.kind.is_some())
            && self.activations.len() >= old.activations.len()
            && self.activations.iter().zip(&old.activations).all(|(n, o)| n.keeps(o))
    }
}

impl Thread {
    /// The instructions that remain to do, in an open or a closed thread.
    pub fn open_instructions(&self) -> impl Iterator<Item = &Message> {
        self.messages.iter().filter(|m| m.open_instruction())
    }

    /// Messages with no kind that may ask for work: the person's after the last message of
    /// the agent, or all of the person's when it wrote none. In an open or a closed thread.
    pub fn inherited(&self) -> impl Iterator<Item = &Message> {
        let from = self
            .messages
            .iter()
            .rposition(|m| m.author == Author::Agent)
            .map_or(0, |i| i + 1);
        self.messages[from..].iter().filter(|m| m.legacy())
    }
}
