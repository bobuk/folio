//! What the window needs from whoever keeps the document (SPEC §1): a snapshot, a way to apply
//! the person's ops, and a word when something changed. Nothing here knows about files: the
//! file host lives in `folio`, CM's in CM.app.

mod memory;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use folio_core::markdown::{Checklist, Include, LostChoice};
use folio_core::{
    Action, BlockChange, BlockHistory, Changes, Document, DoneHistory, Error, MessageId, Op, Preview, Readiness,
    Revert, Selected, Stopped,
};
use folio_look::Saved;

use crate::call::{Call, CallError, Calling};
use crate::completion::CompletionDesk;
use crate::look::Look;
use crate::media::image::ImageFiles;
use crate::motion::Motion;
use crate::notifications::NotificationDesk;
use crate::share::ShareDesk;
use crate::tasks::TaskDesk;
use crate::unfinished::{Place, Unfinished};

pub use memory::MemoryHost;

/// A callback the host calls, from any thread, when the document or a status changed.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// The agent said it works on a question (`folio working --to MSG --note …`, SPEC §5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Working {
    pub note: String,
    /// Seconds since the Unix epoch.
    pub at: i64,
}

/// What the agent does about one choice of the person (`folio working --block ID --event N`).
/// Times are seconds since the epoch.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PickWork {
    /// When the person chose.
    pub at: i64,
    /// When the agent said that it saw this very choice.
    pub acked: Option<i64>,
    /// The work it named last, until a revision or the completion ends it.
    pub work: Option<Rewriting>,
    pub completed: Option<i64>,
    /// Blocks that still must be rewritten because of the choice.
    pub needs: Vec<String>,
}

/// Work on a choice: the blocks being rewritten (none when the agent named none).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Rewriting {
    pub blocks: Vec<String>,
    pub note: String,
    pub at: i64,
}

/// The live status of the agent (SPEC §5): never in the document. Times are seconds since the
/// epoch.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AgentStatus {
    /// Questions the agent said it works on, by the question's message id.
    pub working: BTreeMap<MessageId, Working>,
    /// The last heartbeat of the agent's reader (`wait`, `review`), or when it stopped. A
    /// program polls: it does not say that the agent read anything.
    pub last_seen: Option<i64>,
    /// Since when the reader runs with no break.
    pub since: Option<i64>,
    /// The reader ended in order at `last_seen`.
    pub stopped: bool,
    /// The agent's last call about one event or block.
    pub active: Option<i64>,
    /// When the person asked, by the question's message id.
    pub asked: BTreeMap<MessageId, i64>,
    /// The person's current choices, by decision block.
    pub picks: BTreeMap<String, PickWork>,
}

/// Everything the window draws.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Snapshot {
    pub document: Document,
    /// What holds Done, by the host's policy.
    pub readiness: Readiness,
    pub agent: AgentStatus,
    /// Where the host kept a clashing version (SPEC §4), in words the person can follow: a path
    /// or a name. The window shows it on top.
    pub conflict: Option<String>,
}

impl Snapshot {
    /// The host could not read the document: it has no blocks, and nobody says it is empty;
    /// [`Snapshot::conflict`] says why. What the window knew before is still the last word.
    pub fn failed(&self) -> bool {
        self.conflict.is_some() && self.document.blocks.is_empty() && !self.readiness.empty
    }
}

/// A group of the documents a host keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DocumentGroup {
    /// Not done yet; the list opens with it.
    #[default]
    Open,
    /// Every one, in the order they were opened, the last first.
    Recent,
    Done,
}

/// A document in the list ([`Host::documents`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentRow {
    pub path: PathBuf,
    /// The title, or the file's name when it has none.
    pub title: String,
    pub done: bool,
    /// When it changed last, as the person should read it; empty when nobody knows.
    pub changed: String,
    /// Decisions that wait for the person.
    pub waiting: usize,
    /// An agent reads its events now.
    pub listening: bool,
    /// It is not at `path` any more.
    pub missing: bool,
    /// Why it does not read as it should.
    pub problem: Option<String>,
}

/// What an op of the person did.
#[derive(Clone, Debug)]
pub struct Applied {
    pub changes: Changes,
    /// How to take it back; `None`: it cannot be, or it changed nothing.
    pub action: Option<Action>,
    /// The document is written, but the history of its blocks is not, for this reason.
    pub unsaved: Option<String>,
}

impl From<Changes> for Applied {
    fn from(changes: Changes) -> Applied {
        Applied {
            changes,
            action: None,
            unsaved: None,
        }
    }
}

fn no_history() -> Stopped {
    Stopped::Refused(Error::Refused {
        rule: "history",
        message: "this host keeps no history".into(),
    })
}

/// The keeper of one document. The window calls `snapshot` at start and after every notify,
/// and `apply` for every op of the person; it never reads files.
pub trait Host: 'static {
    fn snapshot(&self) -> Snapshot;
    /// Applies the person's op with the host's policy and keeps the result.
    fn apply(&self, op: Op) -> Result<Changes, Error>;
    /// Keeps `notify` and calls it whenever the document or a status changed, also by another
    /// writer (the agent, a plain editor). The window calls it once, when it starts.
    fn watch(&self, notify: Notify);
    /// CM's look as the host knows it now (the file host reads CM.app's prefs; CM.app gives its
    /// own); the window follows it and calls `notify` when it changes. `None`: CM's defaults.
    fn look(&self) -> Option<Saved> {
        None
    }
    /// The page's look in the host's window: `look` is folio's own in the theme, mode and size of
    /// now, and the host changes what it wants (`look.page`: text styles, surfaces, spacing, the
    /// colours of a choice and of the main button; `look.holds`: what waits for the person). The
    /// window asks on every draw, so keep it cheap; after a change call `notify`.
    fn restyle(&self, look: Look) -> Look {
        look
    }
    /// How much the window moves: transitions, the pen of an agent at work, finished words that come
    /// in a wave. The window asks on every draw, so keep it cheap; after a change call `notify`. The
    /// system's Reduce Motion is over it: the window is then [`Motion::Still`] whatever this says.
    fn motion(&self) -> Motion {
        Motion::Lively
    }
    /// The folder the document's relative paths start from (`src/x.rs:12` in the words): a
    /// press on one opens that file with the system's opener, unless the host's
    /// [`crate::Parts::open_link`] took it. `None`: such a press opens nothing.
    fn files_root(&self) -> Option<PathBuf> {
        None
    }
    /// The host takes questions on the parts of a decision (`Kind::AskPart`). The window then
    /// draws the question, the labels and texts of the options, the own answer and the reason as
    /// Markdown in the page's body text, and a question can be asked about words of each.
    /// `false`: a decision is drawn as before and is asked about as a whole.
    fn decision_parts(&self) -> bool {
        false
    }
    /// The host keeps the words selected for a message apart from its text (`Kind::Quoting`): a
    /// selection over several blocks, or of a message. `false`: the window writes them before the
    /// text as a Markdown quote.
    fn wide_quotes(&self) -> bool {
        false
    }
    /// The window colours code, draws Mermaid diagrams, and gives code its Copy. `false`: code and
    /// diagrams are plain code. Asked once, when the window opens.
    fn code_media(&self) -> bool {
        false
    }
    /// The images of the document. The window reads no file: it asks this on another thread for
    /// each image near the page. `None`: images show their description. Asked once, when the window
    /// opens, and only with [`Host::code_media`].
    fn image_files(&self) -> Option<Arc<dyn ImageFiles>> {
        None
    }
    /// The window keeps open threads beside the words they are on: at the right of them in a wide
    /// window, right after their paragraph in a narrow one. Closed threads are a count at each
    /// block that opens their history, and a thread whose words cannot be told is anchored again
    /// by the person (`Kind::Reanchor` with a block). `false`: every thread stands under its
    /// block, a closed one as a line.
    fn threads_beside(&self) -> bool {
        false
    }
    /// Where the agent finds the document, when it follows it with folio's commands. The window
    /// then says on one line whether the agent listens, and offers to copy a request to go on.
    /// `None`: the host watches its agent itself, and the window has no such line.
    fn document_path(&self) -> Option<PathBuf> {
        None
    }
    /// The documents of a group whose title has `search` in it (in any case; empty: all), in
    /// the order to show, for the list's window ([`crate::run_list`]), which asks again each
    /// second; or why they cannot be read. `None`: the host keeps one document and has no list.
    fn documents(&self, group: DocumentGroup, search: &str) -> Option<Result<Vec<DocumentRow>, String>> {
        let _ = (group, search);
        None
    }
    /// Opens a document of the list in a window of its own; else why not.
    fn open_document(&self, path: &Path) -> Result<(), String> {
        Err(format!("{}: this host has no list", path.display()))
    }
    /// Takes a document off the list. The document itself stays as it is.
    fn forget_document(&self, path: &Path) -> Result<(), String> {
        Err(format!("{}: this host has no list", path.display()))
    }
    /// The window has an outline of the document (⇧⌘O): in the margin of the text, or over it in a
    /// narrow window. It is closed until the person opens it. `false`: no such rows, button or key.
    /// The window asks once, as it opens.
    fn outline(&self) -> bool {
        false
    }
    /// The window searches in the document's words (⌘F). `false`: ⌘F stays the host's.
    fn search(&self) -> bool {
        false
    }
    /// The window goes to the next thing that holds Done («Дальше», ⇧⌘J), and ⌘D, «Готово» and the
    /// list of what holds it lead there. `false`: the list is only words, there is no «Дальше», and
    /// «Готово» is disabled until nothing holds it.
    fn attention(&self) -> bool {
        false
    }
    /// The host keeps instructions: a message of the person with a kind, and what came of it
    /// (`Kind::SetKind`, `Kind::Report`, the kind of an `Ask` or a `Reply`). The window then lets
    /// the person choose the kind and shows the states. False: the window has no such parts, and
    /// every message it sends is a question. Asked once, when the window opens.
    fn instructions(&self) -> bool {
        false
    }
    /// What the person typed in this document and did not send, as the host kept it; an error
    /// says why it cannot be read. The window asks when it opens and after every change.
    /// `None`: the host keeps none, and the window shows nothing about it.
    fn unfinished(&self) -> Option<Result<Vec<Unfinished>, String>> {
        None
    }
    /// Keeps `item` in place of the one at the same [`Place`]. The window calls it in the frame
    /// of each edit; when it returns `Ok`, the input is there after the program is killed. An
    /// error shows in the window, and what was kept before stays whole.
    fn keep_unfinished(&self, item: &Unfinished) -> Result<(), String> {
        let _ = item;
        Ok(())
    }
    /// The words selected for each kept reply. Those of a question are in its place
    /// ([`Place::AskWide`]), also when the host says them here. Only of a host that keeps input.
    fn unfinished_selections(&self) -> Vec<(Place, Selected)> {
        Vec::new()
    }
    /// Keeps the words selected for the reply of `place`, which [`Host::keep_unfinished`] took
    /// before; `None`: it has none now. They go away with the input.
    fn keep_selection(&self, place: &Place, selected: Option<&Selected>) -> Result<(), String> {
        let _ = (place, selected);
        Ok(())
    }
    /// Takes away the input of `place` alone: it was sent, or the person dropped it.
    fn discard_unfinished(&self, place: &Place) -> Result<(), String> {
        let _ = place;
        Ok(())
    }
    /// What the agent changed since the person read it, in the order of the page, a removed block
    /// after the one it stood behind. The window marks these blocks, counts them, leads to them and
    /// compares their words, and gives each back to [`Host::read_changes`] once the person has read
    /// it. It asks when it opens and after every change; an error says why the host cannot tell.
    /// `None`: the host does not follow it, and a block is new while [`folio_core::Block::seen`]
    /// is false.
    fn changes(&self) -> Option<Result<Vec<BlockChange>, String>> {
        None
    }
    /// The person read these changes: (block, [`BlockChange::version`]). A change with another
    /// version by now stays; the document does not change.
    fn read_changes(&self, read: &[(String, String)]) -> Result<(), String> {
        let _ = read;
        Ok(())
    }
    /// What the host can start when the agent is silent or gone, and the run it started. The
    /// window asks when it opens, after every change and as time passes, so keep it cheap.
    /// `None`: the host calls nobody, and the window has no such button.
    fn calling(&self) -> Option<Calling> {
        None
    }
    /// Starts the agent on the conditions the person saw, when they are still true and nobody
    /// answers the document. It returns at once; [`Host::calling`] has the run.
    fn call_agent(&self, call: &Call) -> Result<(), CallError> {
        let _ = call;
        Err(CallError::Answering)
    }
    /// Ends the run [`Host::call_agent`] started, and nothing else.
    fn stop_agent(&self) -> Result<(), String> {
        Ok(())
    }
    /// Where the tasks of a finished document are kept and made. A ready document with steps then
    /// has «Готово и задачи…» beside «Готово»: it finishes the document and opens their preview in
    /// the same window. A finished one has the way to it in the footer. Asked once, when the window
    /// opens. `None`: the host makes tasks its own way (CM), or none, and there are no such buttons.
    fn tasks(&self) -> Option<Arc<dyn TaskDesk>> {
        None
    }
    /// The panel that stays for a few seconds after Done closed the window, with the way back.
    /// Asked once, when the window opens. `None`: the window only closes, and the person opens the
    /// document again where they open every other.
    fn completion(&self) -> Option<Arc<dyn CompletionDesk>> {
        None
    }
    /// Lets the person open the document from their other devices. The window then has a button for
    /// it in its bar. Asked once, when the window opens. `None`: the host has no such thing, and the
    /// window is as it was.
    fn sharing(&self) -> Option<Arc<dyn ShareDesk>> {
        None
    }
    /// Notifications about what the agent did while the person was elsewhere, and what waits for the
    /// app's badge. The window then has a button for their modes in its bar. Asked once, when the
    /// window opens. `None`: the host has none (CM tells the person itself), and the window is as it
    /// was: it compares nothing and calls nothing of the system.
    fn notifications(&self) -> Option<Arc<dyn NotificationDesk>> {
        None
    }
    /// The host keeps the versions of the blocks and takes an action of the person back. The window
    /// then has the history of each block, and ⌘Z undoes what the person did in this window.
    /// `false`: it has neither, and ⌘Z stays the host's. Asked once, when the window opens.
    fn history(&self) -> bool {
        false
    }
    /// The saved versions of `block`, the newest first. The window asks when the person opens them,
    /// and after every change while they are open.
    fn block_history(&self, block: &str) -> BlockHistory {
        let _ = block;
        BlockHistory::default()
    }
    /// [`Host::apply`], with what the window needs to take the op back.
    fn act(&self, op: Op) -> Result<Applied, Error> {
        self.apply(op).map(Applied::from)
    }
    /// What `r` would do to the document as it is now, and what the agent did about the action
    /// since. It changes nothing.
    fn preview(&self, r: &Revert) -> Result<Preview, Stopped> {
        let _ = r;
        Err(no_history())
    }
    /// Does `r`, when it still would do what the person saw in `seen` ([`Preview::still`]); else it
    /// changes nothing and says what it would do now.
    fn revert(&self, r: &Revert, seen: &Preview) -> Result<Applied, Stopped> {
        let _ = (r, seen);
        Err(no_history())
    }
    /// The person may change a done document, at any time: edits, choices, own answers, questions
    /// and replies go to [`Host::apply`] as before Done. The document stays done, the window has no
    /// «Открыть снова», and a window opened on a done document does not close for it. This only
    /// shows the permission: the host gives it in the policy of its `apply`
    /// ([`folio_core::Policy::with_done_edits`]), which refuses all else. Asked on every draw.
    fn edits_done(&self) -> bool {
        false
    }
    /// The outcome the document had at Done and every change since, in order. A host with
    /// [`Host::edits_done`] makes it with [`DoneHistory::after`] from the [`Changes`] of each op and
    /// saves both in one step, before `apply` returns `Ok`. `None`: the document is open, or the
    /// host keeps no such history. It is not [`Host::block_history`], which has a limit.
    fn done_history(&self) -> Option<DoneHistory> {
        None
    }
    /// The person's clock at `at` (seconds since the epoch): seconds to add to UTC.
    fn utc_offset(&self, at: i64) -> i32 {
        let _ = at;
        0
    }
    /// The person may change the words of a block in the window. `false`: the text is not folio's
    /// to write (ordinary Markdown), and a double click on it opens nothing. The window asks when
    /// it opens and after every change.
    fn text_edits(&self) -> bool {
        true
    }
    /// The lists of boxes the person may make decisions. The window then offers «Сделать решением»
    /// under their blocks; until the person agrees, a list is text. Asked as [`Host::text_edits`].
    fn checklists(&self) -> Vec<Checklist> {
        Vec::new()
    }
    /// The person makes `list` a decision, with option `pick` chosen where they had to choose one
    /// mark of several. An error says why it stayed text.
    fn make_decision(&self, list: &Checklist, pick: Option<usize>) -> Result<(), String> {
        let _ = (list, pick);
        Err("this host makes no decisions of lists".into())
    }
    /// Decisions whose list the text does not have any more, or has more than once. The window
    /// shows them at the end of the page. Asked as [`Host::text_edits`].
    fn lost_choices(&self) -> Vec<LostChoice> {
        Vec::new()
    }
    /// Where a clean copy of the document could go: a name nothing has yet, in a folder to start
    /// from. The window then has «Сохранить чистую копию», and the person chooses the file.
    /// `None`: it has no such button.
    fn clean_copy(&self) -> Option<PathBuf> {
        None
    }
    /// Writes the clean copy to the new file `to`. The host writes over nothing, and an error says
    /// why nothing is saved.
    fn save_clean_copy(&self, to: &Path, with: Include) -> Result<(), String> {
        let _ = with;
        Err(format!("{}: this host saves no copies", to.display()))
    }
}
