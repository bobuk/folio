//! Threads: a question on some words of a block, its answers and suggestions (SPEC §2).

use serde::{Deserialize, Serialize};

use super::{Anchor, Author, ContentVersion, MessageId, SuggestionId, ThreadId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadState {
    #[default]
    Open,
    Closed,
}

/// One message. The person's messages are questions, the agent's are answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub author: Author,
    pub text: String,
    /// For an answer: the question it answers.
    #[serde(default)]
    pub in_reply_to: Option<MessageId>,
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

    /// The latest question of the person.
    pub fn last_question(&self) -> Option<&Message> {
        self.messages.iter().rev().find(|m| m.author == Author::Person)
    }

    /// The person's messages nothing answers yet (SPEC §5: a pending question): no
    /// message or suggestion names it in `in_reply_to`. None in a closed thread.
    pub fn unanswered(&self) -> impl Iterator<Item = &Message> {
        let answered = |id: &MessageId| {
            self.messages.iter().any(|m| m.in_reply_to.as_ref() == Some(id))
                || self.suggestions.iter().any(|s| s.in_reply_to.as_ref() == Some(id))
        };
        self.messages
            .iter()
            .filter(move |m| !self.closed() && m.author == Author::Person && !answered(&m.id))
    }

    /// The person spoke last and nothing answers it yet: the thread is open, its last
    /// message is a question and no suggestion replies to it.
    pub fn awaits_answer(&self) -> bool {
        let Some(last) = self.messages.last() else {
            return false;
        };
        !self.closed()
            && last.author == Author::Person
            && !self
                .suggestions
                .iter()
                .any(|s| s.in_reply_to.as_ref() == Some(&last.id))
    }
}
