//! Saved versions of a block and the way back to one (SPEC §4, «The history of a block»). The
//! words of a version are a [`Passage`]; who keeps them, and for how long, is the host's: a
//! document has no history of its own.

use serde::{Deserialize, Serialize};

use super::{Author, ContentVersion, MessageId, Passage, Reason, SuggestionId, SuggestionStatus, ThreadId};

/// Who made a version, as far as the host knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Writer {
    Person,
    Agent,
    Daemon,
    /// Somebody changed the document past the host: it only found the change.
    Unknown,
}

impl From<Author> for Writer {
    fn from(a: Author) -> Writer {
        match a {
            Author::Person => Writer::Person,
            Author::Agent => Writer::Agent,
            Author::Daemon => Writer::Daemon,
        }
    }
}

/// An action of the person that can be undone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// Chose an option, or confirmed the one the agent chose.
    Pick,
    /// Wrote an own answer.
    Own,
    /// Wrote the words of a block.
    Edit,
    /// Put back an earlier version.
    Restore,
    /// Closed a thread.
    Close,
    /// Accepted a suggestion.
    Accept,
}

/// What made a version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// The words before the first change the host saved.
    First,
    /// The block was added or revised.
    Written,
    Edited,
    /// An option or an own answer was chosen.
    Picked,
    Accepted {
        thread: ThreadId,
        suggestion: SuggestionId,
    },
    /// Version `version` was put back.
    Restored {
        version: u64,
    },
    /// An action of the person was undone.
    Undone {
        action: ActionKind,
        event: u64,
    },
    /// The whole document was written anew.
    Replaced,
    /// The host wrote it and could not save it then: its time is when it was saved.
    Late,
    /// The host found it: nobody said who changed it, and its time is when it was found.
    Found,
}

/// One saved version of a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    /// Its number in the document; it only grows.
    pub id: u64,
    /// Seconds since the epoch.
    pub at: i64,
    pub by: Writer,
    pub cause: Cause,
    /// Why, as the agent said it.
    pub reasons: Vec<Reason>,
    /// `None`: the words could not be kept, so they are neither shown nor put back.
    pub words: Option<Passage>,
}

/// The saved versions of one block.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BlockHistory {
    /// The newest first.
    pub versions: Vec<Version>,
    /// Older versions of the document went to make room.
    pub dropped: bool,
    /// Versions of the document that cannot be read.
    pub damaged: usize,
    /// Why the versions cannot be kept or read now; the newest may be missing here.
    pub unsaved: Option<String>,
}

/// What the agent did after an action of the person, so that taking it back needs a look.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reaction {
    /// It said that it saw the action. A queue it only read is no reaction.
    Seen,
    /// It said that it works on it, with its note.
    Working(String),
    /// It said that it finished with it.
    Finished,
    Replied(MessageId),
    /// It changed this block for it.
    Edited(String),
}

/// An agent's change that stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub block: String,
    /// Before the agent changed it, when that is known.
    pub was: Option<Passage>,
    pub now: Option<Passage>,
}

/// A block before and after a restore or an undo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub block: String,
    pub now: Passage,
    pub then: Passage,
}

/// What a restore or an undo would do, to the letter. The person confirms this very value: when
/// it is another one at the write, nothing is written.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Preview {
    /// The version of the block it is about, also of what a reader does not see.
    pub base: Option<ContentVersion>,
    /// Blocks whose words change.
    pub blocks: Vec<Turn>,
    /// The thread that opens again.
    pub thread: Option<ThreadId>,
    /// Suggestions that are undecided again, or out of date.
    pub suggestions: Vec<(SuggestionId, SuggestionStatus)>,
    /// Blocks the agent will have to rewrite for it, and those it will not have to any more. One
    /// that waits for something else is in neither.
    pub rewrite: Vec<String>,
    pub settled: Vec<String>,
    /// Open threads whose words will have no certain place.
    pub homeless: Vec<ThreadId>,
    /// The person's confirmation of the decision goes.
    pub unconfirmed: bool,
    pub reactions: Vec<Reaction>,
    pub kept: Vec<Kept>,
}

impl Preview {
    /// The agent did something about the action: the person looks at the result first.
    pub fn asks(&self) -> bool {
        !self.reactions.is_empty() || !self.kept.is_empty()
    }

    /// The person who saw this may still have it done when `now` is what it would do: the same
    /// result, and no first word of the agent. More of its words change nothing.
    pub fn still(&self, now: &Preview) -> bool {
        let result = |p: &Preview| Preview {
            reactions: Vec::new(),
            ..p.clone()
        };
        result(self) == result(now) && (self.asks() || !now.asks())
    }
}
