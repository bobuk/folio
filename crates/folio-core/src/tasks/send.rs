//! Where tasks go, what a destination can do, and what came of each send. The host keeps a
//! [`Record`] beside the document; nothing in it allows a send: only an [`Approval`] does, and
//! that is made by a click of the person and never read from anywhere.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Edits, Task, TaskId};
use crate::model::ContentVersion;

/// The version of a [`Record`].
pub const VERSION: u32 = 1;

/// One place the person chose for the tasks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Destination {
    /// A project of CM, by its slug.
    Cm { project: String },
    /// `owner/name`, or `host/owner/name`.
    #[serde(rename = "github")]
    GitHub { repository: String },
    /// A Markdown file.
    Markdown { file: String },
}

impl Destination {
    /// Its identity in the record: the same place is the same key.
    pub fn key(&self) -> String {
        match self {
            Destination::Cm { project } => format!("cm:{project}"),
            Destination::GitHub { repository } => {
                let r = repository.to_ascii_lowercase();
                format!("github:{}", r.strip_prefix("github.com/").unwrap_or(&r))
            }
            Destination::Markdown { file } => format!("markdown:{file}"),
        }
    }

    /// The person has not said yet which project, repository or file.
    pub fn blank(&self) -> bool {
        let (Destination::Cm { project: what }
        | Destination::GitHub { repository: what }
        | Destination::Markdown { file: what }) = self;
        what.trim().is_empty()
    }
}

/// Who can read a repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Public,
    Private,
    Internal,
    /// The command did not say.
    Unknown,
}

/// Why nothing can be sent there now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", content = "what", rename_all = "snake_case")]
pub enum Unavailable {
    /// Say first which project, repository or file.
    Blank,
    /// The command is not on this computer.
    Missing(String),
    /// The command is too old: it has no such option.
    Old(String),
    /// There is no such project.
    Project(String),
    /// The repository cannot be read, or its name is none; the command's words.
    Repository(String),
    /// The file cannot take tasks; why.
    File(String),
    /// The command failed; its words.
    Failed(String),
}

/// How the destination takes the edges between tasks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relations {
    /// As relationships of its own.
    Native,
    /// As words, because the command has no option for them.
    TextOldCommand,
    /// As words, because the repository does not take them.
    TextRepository,
    /// As words: a file has nothing else.
    Text,
}

/// What a check of the destination found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<Unavailable>,
    pub relations: Relations,
    /// Of a repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
    /// The projects there are to choose from, by slug.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

impl Report {
    pub fn ready(relations: Relations) -> Report {
        Report {
            unavailable: None,
            relations,
            visibility: None,
            choices: Vec::new(),
        }
    }

    pub fn not(why: Unavailable) -> Report {
        Report {
            unavailable: Some(why),
            ..Report::ready(Relations::Text)
        }
    }

    /// Others may read what is sent there: the person confirms the exact words first.
    pub fn exposed(&self) -> bool {
        matches!(self.visibility, Some(Visibility::Public | Visibility::Unknown))
    }
}

/// A task as the destination has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    /// The id the next tasks name it by.
    pub id: String,
    /// How the person knows it (`#12`, `app#03`).
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// What did not work though it was made, in the command's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SentState {
    /// Written before the send. Found with nobody sending, it says that the task may be there.
    Sending {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    Created(Made),
    /// It is certainly not there.
    Failed {
        error: String,
    },
}

/// The last send of one task to one destination.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    #[serde(flatten)]
    pub state: SentState,
    /// When it was sent, in seconds since the epoch.
    pub at: i64,
    pub title: String,
    /// The tasks merged into it then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<TaskId>,
    /// The words that were sent.
    pub words: ContentVersion,
}

/// What the host keeps for the tasks of one document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// [`VERSION`].
    pub folio_tasks: u32,
    /// [`super::document_key`] when it was first kept.
    pub document: String,
    #[serde(default)]
    pub edits: Edits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<Destination>,
    /// What the last check of `destination` found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    /// By [`Destination::key`] and task.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sent: BTreeMap<String, BTreeMap<TaskId, Sent>>,
}

impl Record {
    pub fn new(document: String) -> Record {
        Record {
            folio_tasks: VERSION,
            document,
            edits: Edits::default(),
            destination: None,
            report: None,
            sent: BTreeMap::new(),
        }
    }

    /// The last send of `task` to `to`, also under the id of a task merged into it.
    pub fn sent_to(&self, to: &Destination, task: &Task) -> Option<(&TaskId, &Sent)> {
        let there = self.sent.get(&to.key())?;
        let of = |id: &TaskId| there.iter().find(|(k, s)| *k == id || s.merged.contains(id));
        task.covers().find_map(of)
    }

    /// The task is at some destination, or may be there.
    pub fn may_exist(&self, task: &Task) -> bool {
        let there = |(k, s): (&TaskId, &Sent)| {
            let same = task.covers().any(|id| id == k || s.merged.contains(id));
            same && !matches!(s.state, SentState::Failed { .. })
        };
        self.sent.values().flatten().any(there)
    }

    /// The mark of a task at a destination, for each task it covers. A comment of Markdown.
    pub fn mark(&self, task: &Task) -> String {
        let ids: Vec<String> = task.covers().map(|id| self.token(id)).collect();
        format!("<!-- folio-task: {} -->", ids.join(" "))
    }

    /// What to look for at the destination to know that task `id` is there.
    pub fn token(&self, id: &TaskId) -> String {
        format!("{}/{id}", self.document)
    }
}

/// Where a task is now, for the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum TaskState {
    /// Not sent yet.
    New,
    /// Not sent, because a task before it failed or is not certain.
    Blocked {
        by: Vec<TaskId>,
    },
    /// On its way.
    Sending,
    Created {
        #[serde(flatten)]
        made: Made,
        /// The person edited it since; the change is only here.
        changed: bool,
    },
    Failed {
        error: String,
    },
    /// It may be there: nothing is sent again until the destination says.
    Unresolved {
        error: Option<String>,
    },
}

/// The click of the person: these very words to this very place. It has no form in a file, an
/// argument or a variable, so nothing but a program that shows the words can make one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    pub destination: Destination,
    /// [`super::Preview::words`] as the person saw it.
    pub words: ContentVersion,
    /// The person confirmed the exact words for a repository others can read.
    pub publish: bool,
}

/// Why a creation sent nothing, or stopped.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("choose first where the tasks go")]
    Nowhere,
    #[error("another window sends the tasks now")]
    Busy,
    #[error("the tasks, the destination or who can read it changed since you saw them; look again")]
    Changed,
    #[error("others can read this repository: confirm it and the exact words first")]
    Unconfirmed,
    #[error("the dependencies must be corrected first")]
    Problems,
    #[error("there is nothing to send")]
    Nothing,
    #[error("the destination takes no tasks now")]
    Unavailable(Unavailable),
    /// The host could not read or keep something, in its own words.
    #[error("{0}")]
    Kept(String),
}

impl Refusal {
    /// The key of the refusal for the window's words.
    pub fn rule(&self) -> &'static str {
        match self {
            Refusal::Nowhere => "send_nowhere",
            Refusal::Busy => "send_busy",
            Refusal::Changed => "send_changed",
            Refusal::Unconfirmed => "send_unconfirmed",
            Refusal::Problems => "send_problems",
            Refusal::Nothing => "send_nothing",
            Refusal::Unavailable(_) => "send_unavailable",
            Refusal::Kept(_) => "task_kept",
        }
    }
}
