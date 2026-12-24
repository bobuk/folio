//! The tasks a finished document asks for (SPEC §9): taken from the outcome and its blocks,
//! edited by the person, and shown with what each destination would get. Pure: it sends and
//! writes nothing.
//!
//! - [`extract`]: which blocks are steps, and the tasks, sources and edges they give.
//! - [`edit`]: the person's changes over them, kept apart from the document.
//! - [`send`]: destinations, and what came of each send.
//! - [`preview`]: the one view the window and `folio tasks --json` show, with the exact words
//!   that would go out.

pub mod edit;
pub mod extract;
pub mod preview;
pub mod privacy;
pub mod send;
mod steps;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use edit::{Edit, EditError, Edits};
pub use preview::{Payload, Preview, Problem, Relation, TaskView};
pub use send::{
    Approval, Destination, Made, Record, Refusal, Relations, Report, Sent, SentState, TaskState, Unavailable,
    Visibility,
};

use crate::model::{ContentVersion, Document, InstructionState, MessageId, Report as AgentReport};
use crate::result::Choice;

/// The identity of a task: `k` and 12 hex characters. It comes from where the task is in the
/// document (its block and the words of its item, or its message), so it is the same after a
/// restart, in another window, and when other items come, go or move.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TaskId(String);

impl TaskId {
    fn of(from: &impl Serialize) -> TaskId {
        TaskId(format!("k{}", &ContentVersion::of(from).to_string()[..12]))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The identity of a document for its tasks: 16 hex characters of its file's name, its title and
/// the time of its Done. The host keeps the first one, so a new title or Done does not change it.
pub fn document_key(name: &str, doc: &Document) -> String {
    let of = (name, &doc.meta.title, doc.meta.done_at);
    ContentVersion::of(&of).to_string()[..16].to_owned()
}

/// Where the words of a task come from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub block: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// The number of the list item in the block, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<usize>,
    /// The person's instruction, when the task is made of one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<MessageId>,
    /// The full words there.
    pub text: String,
    /// The words of the block around its list.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub around: String,
}

/// One task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: TaskId,
    /// Its version for the next [`Edit`].
    pub version: ContentVersion,
    pub title: String,
    /// The work, in Markdown.
    pub description: String,
    /// It is sent with the others. Off for an item that is ticked in the document.
    pub selected: bool,
    pub sources: Vec<Source>,
    /// The decisions it follows, by block.
    pub decisions: Vec<String>,
    /// The person's instructions on its words.
    pub instructions: Vec<RelatedInstruction>,
    /// The tasks that come before it.
    pub depends_on: Vec<TaskId>,
    /// Dependencies that lead nowhere: a block or a task that is not there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// The tasks the person merged into it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<TaskId>,
}

impl Task {
    /// Sets the version again after a change.
    fn versioned(mut self) -> Task {
        self.version = ContentVersion::of(&(
            &self.title,
            &self.description,
            &self.decisions,
            &self.depends_on,
            &self.missing,
            &self.merged,
        ));
        self
    }

    /// Its own id and those of the tasks merged into it.
    pub fn covers(&self) -> impl Iterator<Item = &TaskId> {
        std::iter::once(&self.id).chain(&self.merged)
    }
}

/// A decision with what was chosen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelatedDecision {
    pub block: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    pub question: String,
    pub choice: Choice,
    /// The words of the choice; the options nobody chose are not here.
    pub answer: String,
}

/// An instruction of the person that was not taken back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelatedInstruction {
    pub message: MessageId,
    pub block: String,
    pub quote: String,
    pub text: String,
    pub state: InstructionState,
    /// It is work still to do; the others are here to read, and no new work.
    pub remaining: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<AgentReport>,
}

/// The tasks of a document, with what belongs to none of them.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Plan {
    /// In the order of the document.
    pub tasks: Vec<Task>,
    /// Every decision of the document that has an answer.
    pub decisions: Vec<RelatedDecision>,
    /// Instructions whose place is no task's.
    pub unmatched: Vec<RelatedInstruction>,
    /// Tasks the person took out.
    pub removed: Vec<Task>,
}

impl Plan {
    pub fn task(&self, id: &TaskId) -> Option<&Task> {
        self.tasks.iter().find(|t| &t.id == id)
    }

    /// Decisions no task follows.
    pub fn loose_decisions(&self) -> impl Iterator<Item = &RelatedDecision> {
        let used = |d: &&RelatedDecision| !self.tasks.iter().any(|t| t.decisions.contains(&d.block));
        self.decisions.iter().filter(used)
    }

    /// The tasks that come after `id`, whose edges a removal takes away.
    pub fn followers(&self, id: &TaskId) -> Vec<TaskId> {
        let after = self.tasks.iter().filter(|t| t.depends_on.contains(id));
        after.map(|t| t.id.clone()).collect()
    }
}
