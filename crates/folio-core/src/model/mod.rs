//! The model (SPEC §2): a document of blocks and threads. Every type is serde with
//! stable snake_case JSON; nothing here knows the file format (the markdown module keeps
//! byte spans of its own, keyed by block, thread and message ids).

mod anchor;
mod block;
mod change;
mod decision;
mod history;
mod ids;
mod instruction;
mod part;
mod thread;
mod version;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use anchor::{Anchor, CONTEXT_CHARS, Resolution, byte_range, char_range};
pub use block::{Attrs, Block, Content, Section};
pub use change::{BlockChange, Body, ChangeKind, Choice, Passage, Question, Reason};
pub use decision::{Decision, DecisionOption, WaitReason, pair_options};
pub use history::{ActionKind, BlockHistory, Cause, Kept, Preview, Reaction, Turn, Version, Writer};
pub use ids::{ID_SPACE, MessageId, OptionId, SuggestionId, ThreadId};
pub use instruction::{Activation, InstructionState, MessageKind, Report, ReportOutcome};
pub use part::{Part, PartKind, PartText};
pub use thread::{Message, Selected, Suggestion, SuggestionStatus, Thread, ThreadState};
pub use version::ContentVersion;

/// Who wrote a block, a message or an op. CM calls its agent the Analyst.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    Person,
    Agent,
    Daemon,
}

/// Where the document is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocState {
    #[default]
    Open,
    /// Done (standalone) or accepted (CM): the result is a snapshot.
    Done,
}

/// The front matter.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Meta {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub state: DocState,
    /// Seconds since the Unix epoch.
    #[serde(default)]
    pub done_at: Option<i64>,
    /// Keys folio does not know, kept as they are.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// The three-line TL;DR over the document (CM decision 44).
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Tldr {
    pub decided: String,
    #[serde(default)]
    pub from_you: Option<String>,
    #[serde(default)]
    pub risk: Option<String>,
}

/// A plan or a Draft with its discussion.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Document {
    #[serde(default)]
    pub meta: Meta,
    /// Grows by one with every applied op (CM's op log counts by it).
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub tldr: Tldr,
    /// Text before the first block.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub preamble: String,
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub threads: Vec<Thread>,
}

impl Document {
    pub fn block(&self, id: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.id == id)
    }

    pub fn thread(&self, id: &ThreadId) -> Option<&Thread> {
        self.threads.iter().find(|t| &t.id == id)
    }

    pub fn done(&self) -> bool {
        self.meta.state == DocState::Done
    }

    /// The agent has written the document: a TL;DR or a block of its own. Before that,
    /// blocks the person added do not stop the agent's first `write`.
    pub fn agent_started(&self) -> bool {
        !self.tldr.decided.is_empty() || self.blocks.iter().any(|b| b.author == Author::Agent)
    }

    /// Threads whose last message is a question with no answer yet.
    pub fn open_threads(&self) -> impl Iterator<Item = &Thread> {
        self.threads.iter().filter(|t| t.awaits_answer())
    }

    /// The suggestion with this id and its thread.
    pub fn suggestion(&self, id: &SuggestionId) -> Option<(&Thread, &Suggestion)> {
        self.threads
            .iter()
            .find_map(|t| t.suggestions.iter().find(|s| &s.id == id).map(|s| (t, s)))
    }
}
