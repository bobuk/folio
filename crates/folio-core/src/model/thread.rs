//! Threads: a question on some words of a block, its answers and suggestions (SPEC §2).

use serde::{Deserialize, Serialize};

use super::{Activation, Anchor, Author, ContentVersion, MessageId, MessageKind, SuggestionId, ThreadId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadState {
    #[default]
    Open,
    Closed,
}

/// What the person selected for a message, when the anchor of its thread cannot say it: words of
/// several blocks or parts of a decision, words between blocks, or words of another message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selected {
    /// All the words, in the order they are read; never blank.
    pub text: String,
    /// The blocks they are in, in the order of the document. Empty for words of a message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<String>,
    /// The message they are in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<MessageId>,
}

/// One message. The person's are questions or instructions, the agent's are answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub author: Author,
    pub text: String,
    /// For an answer: the question it answers.
    #[serde(default)]
    pub in_reply_to: Option<MessageId>,
    /// What the person asks for. `None`: the agent's, or a message older than the kinds
    /// ([`Message::legacy`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<MessageKind>,
    /// Each time it was made an instruction, oldest first. The last one is current; every
    /// earlier one is withdrawn, and so is the last one of a question.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub activations: Vec<Activation>,
    /// The words the person selected for it ([`Selected`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<Selected>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionStatus {
    Proposed,
    Accepted,
    Rejected,
    /// The block changed after it was made: it can no longer be accepted.
    Stale,
}

/// A new text for the anchored words, made on block version `base`. Kept after it is
/// decided, so the result can list it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    pub id: SuggestionId,
    #[serde(default)]
    pub in_reply_to: Option<MessageId>,
    pub base: ContentVersion,
    pub text: String,
    pub status: SuggestionStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub id: ThreadId,
    pub anchor: Anchor,
    #[serde(default)]
    pub state: ThreadState,
    pub messages: Vec<Message>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<Suggestion>,
}

impl Thread {
    /// The block it is on.
    pub fn block(&self) -> &str {
        &self.anchor.block
    }

    pub fn closed(&self) -> bool {
        self.state == ThreadState::Closed
    }

    /// The id the next message takes.
    pub fn next_message_id(&self) -> MessageId {
        MessageId::new(self.id.clone(), self.messages.len() as u32 + 1)
    }

    pub fn message(&self, id: &MessageId) -> Option<&Message> {
        self.messages.iter().find(|m| &m.id == id)
    }

    /// The latest message of the person.
    pub fn last_question(&self) -> Option<&Message> {
        self.messages.iter().rev().find(|m| m.author == Author::Person)
    }

    fn suggested_for(&self, id: &MessageId) -> bool {
        self.suggestions.iter().any(|s| s.in_reply_to.as_ref() == Some(id))
    }

    /// The person's questions nothing answers yet (SPEC §5: a pending question): no
    /// message or suggestion names it in `in_reply_to`. None in a closed thread, and no
    /// instruction: it waits for work, not for an answer.
    pub fn unanswered(&self) -> impl Iterator<Item = &Message> {
        let answered =
            |id: &MessageId| self.messages.iter().any(|m| m.in_reply_to.as_ref() == Some(id)) || self.suggested_for(id);
        self.messages.iter().filter(move |m| {
            !self.closed() && m.author == Author::Person && m.kind != Some(MessageKind::Instruction) && !answered(&m.id)
        })
    }

    /// The question the thread waits on: the thread is open, its last message (instructions
    /// aside) is the person's and no suggestion replies to it.
    pub fn waiting_question(&self) -> Option<&Message> {
        let last = self
            .messages
            .iter()
            .rev()
            .find(|m| m.kind != Some(MessageKind::Instruction))?;
        (!self.closed() && last.author == Author::Person && !self.suggested_for(&last.id)).then_some(last)
    }

    /// The person spoke last and nothing answers it yet ([`Thread::waiting_question`]).
    pub fn awaits_answer(&self) -> bool {
        self.waiting_question().is_some()
    }
}
