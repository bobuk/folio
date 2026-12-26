//! CM's Draft JSON as cm-model writes it today (`cm-model/src/draft.rs`, `draft_op.rs`,
//! `draft_accept.rs`, `draft_spec.rs`): the same fields, order and serde attributes, so a
//! stored Draft reads and writes back byte for byte. `P` is CM's TicketPlan; it stays CM's. One
//! field is new: `done_history`, there only once the person changed an accepted Draft.

use folio_core::DoneHistory;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftAuthor {
    Person,
    Analyst,
    Daemon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Goal,
    #[default]
    WhatWeDo,
    Bounds,
    HowToCheck,
    FindingOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitReason {
    Irreversible,
    Scope,
    NoRecommendation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftOption {
    pub label: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub question: String,
    pub options: Vec<DraftOption>,
    pub chosen: Option<usize>,
    #[serde(default)]
    pub own: Option<String>,
    pub recommended: Option<usize>,
    #[serde(default)]
    pub reason: String,
    pub decided_by: DraftAuthor,
    #[serde(default)]
    pub waits: Option<WaitReason>,
    #[serde(default)]
    pub product: bool,
}

impl Decision {
    /// CM's `Decision::waiting`: it waits and the person has not decided.
    pub fn waiting(&self) -> bool {
        self.waits.is_some() && self.decided_by != DraftAuthor::Person
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BlockContent {
    Text { text: String },
    Decision(Decision),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub id: String,
    pub section: Section,
    pub version: u32,
    pub author: DraftAuthor,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub rewrite: bool,
    pub seen: bool,
    pub content: BlockContent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub block: String,
    pub start: usize,
    pub end: usize,
    pub quote: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub author: DraftAuthor,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: u32,
    pub anchor: Anchor,
    pub thread: Vec<Message>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Tldr {
    pub decided: String,
    #[serde(default)]
    pub from_you: Option<String>,
    #[serde(default)]
    pub risk: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DraftState {
    #[default]
    Open,
    Accepted {
        at: i64,
        auto: bool,
        /// Old data, see [`crate::Lifecycle::undo_until`].
        undo_until: Option<i64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft<P = Value> {
    pub request: u64,
    pub version: u64,
    pub tldr: Tldr,
    pub blocks: Vec<Block>,
    pub comments: Vec<Comment>,
    pub state: DraftState,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub plan: Option<P>,
    /// See [`crate::CmDraft::done_history`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_history: Option<DoneHistory>,
}

fn none<P>() -> Option<P> {
    None
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewBlock {
    pub id: String,
    #[serde(default)]
    pub section: Section,
    #[serde(default)]
    pub depends_on: Vec<String>,
    pub content: BlockContent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PersonOp {
    Pick {
        block: String,
        option: usize,
    },
    Own {
        block: String,
        text: String,
    },
    Edit {
        block: String,
        text: String,
    },
    Add {
        id: String,
        #[serde(default)]
        section: Section,
        #[serde(default)]
        after: Option<String>,
        text: String,
    },
    Comment {
        block: String,
        start: usize,
        end: usize,
        text: String,
    },
    Reply {
        comment: u32,
        text: String,
    },
    Seen {
        #[serde(default)]
        blocks: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum AnalystOp<P = Value> {
    Write {
        tldr: Tldr,
        blocks: Vec<NewBlock>,
    },
    Revise {
        block: String,
        base: u32,
        content: BlockContent,
        #[serde(default)]
        depends_on: Option<Vec<String>>,
    },
    Add {
        #[serde(default)]
        after: Option<String>,
        block: NewBlock,
    },
    Tldr {
        tldr: Tldr,
    },
    Answer {
        comment: u32,
        text: String,
    },
    Plan {
        plan: P,
    },
}

/// One entry of the op log (`draft_ops.op`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum DraftOp<P = Value> {
    Person(PersonOp),
    Analyst(AnalystOp<P>),
    Daemon { step: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Readiness {
    pub waiting: Vec<String>,
    pub rewriting: Vec<String>,
    pub open_comments: Vec<u32>,
    pub empty: bool,
}

impl Readiness {
    pub fn ready(&self) -> bool {
        self.waiting.is_empty() && self.rewriting.is_empty() && self.open_comments.is_empty() && !self.empty
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecDecision {
    pub block: String,
    pub question: String,
    pub answer: String,
    pub decided_by: DraftAuthor,
    pub product: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spec {
    pub request: u64,
    pub draft_version: u64,
    pub tldr: Tldr,
    pub decisions: Vec<SpecDecision>,
    pub markdown: String,
}
