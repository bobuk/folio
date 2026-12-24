//! What the window needs from whoever keeps the document (SPEC §1): a snapshot, a way to apply
//! the person's ops, and a word when something changed. Nothing here knows about files: the
//! file host lives in `folio`, CM's in CM.app.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use folio_core::{BlockChange, Changes, Document, Error, MessageId, Op, Policy, Readiness, apply};
use folio_look::Saved;

use crate::call::{Call, CallError, Calling};
use crate::look::Look;
use crate::tasks::TaskDesk;
use crate::unfinished::{Place, Unfinished};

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
    /// The window has an outline of the document: on the left of the text, or over it in a narrow
    /// window (⇧⌘O). `false`: no such column, button or key. The window asks once, as it opens.
    fn outline(&self) -> bool {
        false
    }
    /// The window searches in the document's words (⌘F). `false`: ⌘F stays the host's.
    fn search(&self) -> bool {
        false
    }
    /// The window goes to the next thing that waits for the person (⇧⌘J), and while something
    /// holds Done, ⌘D and the list of what holds it lead there. `false`: the list is only words,
    /// and «Готово» is disabled.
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
    /// Where the tasks of a finished document are kept and made. The window then shows their
    /// preview after Done, and a review's window stays for it. Asked once, when the window opens.
    /// `None`: the host makes tasks its own way (CM), or none, and the window is as it was.
    fn tasks(&self) -> Option<Arc<dyn TaskDesk>> {
        None
    }
}

/// A host in memory, for tests and the demo. Clones share one document.
#[derive(Clone)]
pub struct MemoryHost {
    inner: Arc<Mutex<Inner>>,
}

/// How a host changes the look of the page.
type Restyle = Arc<dyn Fn(Look) -> Look + Send + Sync>;

struct Inner {
    doc: Document,
    policy: Policy,
    agent: AgentStatus,
    conflict: Option<String>,
    look: Option<Saved>,
    restyle: Option<Restyle>,
    root: Option<PathBuf>,
    path: Option<PathBuf>,
    parts: bool,
    beside: bool,
    navigation: bool,
    instructions: bool,
    /// The unfinished input; `None`: this host keeps none.
    unfinished: Option<Vec<Unfinished>>,
    /// Why it cannot be kept now.
    broken: Option<String>,
    /// The agent's unread changes; `None`: this host does not follow them.
    changes: Option<Vec<BlockChange>>,
    calling: Option<Calling>,
    /// The calls the person made, and what each one gets.
    calls: Vec<Call>,
    answer: Result<(), CallError>,
    stops: usize,
    tasks: Option<Arc<dyn TaskDesk>>,
    applied: Vec<Op>,
    watchers: Vec<Notify>,
}

impl MemoryHost {
    pub fn new(doc: Document, policy: Policy) -> MemoryHost {
        MemoryHost {
            inner: Arc::new(Mutex::new(Inner {
                doc,
                policy,
                agent: AgentStatus::default(),
                conflict: None,
                look: None,
                restyle: None,
                root: None,
                path: None,
                parts: false,
                beside: false,
                navigation: false,
                instructions: false,
                unfinished: None,
                broken: None,
                changes: None,
                calling: None,
                calls: Vec::new(),
                answer: Ok(()),
                stops: 0,
                tasks: None,
                applied: Vec::new(),
                watchers: Vec::new(),
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Changes the shared state, then tells every watcher (outside the lock).
    fn change<T>(&self, f: impl FnOnce(&mut Inner) -> T) -> T {
        let (out, watchers) = {
            let mut i = self.lock();
            let out = f(&mut i);
            (out, i.watchers.clone())
        };
        watchers.iter().for_each(|w| w());
        out
    }

    pub fn document(&self) -> Document {
        self.lock().doc.clone()
    }

    /// The ops applied so far, in order (any author).
    pub fn applied(&self) -> Vec<Op> {
        self.lock().applied.clone()
    }

    /// The agent works on question `to`; it is seen at `at`.
    pub fn working(&self, to: MessageId, note: &str, at: i64) {
        self.change(|i| {
            i.agent.working.insert(
                to,
                Working {
                    note: note.to_owned(),
                    at,
                },
            );
            i.agent.last_seen = Some(at);
        });
    }

    /// The agent's reader polled at `at`.
    pub fn agent_seen(&self, at: i64) {
        self.change(|i| i.agent.last_seen = Some(at));
    }

    /// Changes the agent's status as a host would after its commands.
    pub fn set_agent(&self, f: impl FnOnce(&mut AgentStatus)) {
        self.change(|i| f(&mut i.agent));
    }

    /// The document is at `path` for the agent ([`Host::document_path`]).
    pub fn with_document_path(self, path: impl Into<PathBuf>) -> MemoryHost {
        self.lock().path = Some(path.into());
        self
    }

    /// Threads stand beside their words ([`Host::threads_beside`]).
    pub fn with_threads_beside(self) -> MemoryHost {
        self.lock().beside = true;
        self
    }

    /// Questions on the parts of a decision are taken ([`Host::decision_parts`]).
    pub fn with_decision_parts(self) -> MemoryHost {
        self.lock().parts = true;
        self
    }

    /// The window has the outline, the search and the way to what waits ([`Host::outline`],
    /// [`Host::search`], [`Host::attention`]).
    pub fn with_navigation(self) -> MemoryHost {
        self.lock().navigation = true;
        self
    }

    /// The document is `doc` now, as after an edit of its file by hand.
    pub fn set_document(&self, doc: Document) {
        self.change(|i| i.doc = doc);
    }

    /// The host takes instructions ([`Host::instructions`]).
    pub fn with_instructions(self) -> MemoryHost {
        self.lock().instructions = true;
        self
    }

    /// Keeps unfinished input, as folio's file host does ([`Host::unfinished`]).
    pub fn with_unfinished(self) -> MemoryHost {
        self.lock().unfinished = Some(Vec::new());
        self
    }

    /// From now on the input cannot be kept, for this reason; `None`: it can again.
    pub fn break_unfinished(&self, why: Option<&str>) {
        self.lock().broken = why.map(str::to_owned);
    }

    /// The document is `doc` now, and these changes of the agent in it are unread
    /// ([`Host::changes`]).
    pub fn set_changes(&self, doc: Document, changes: Vec<BlockChange>) {
        self.change(|i| {
            i.doc = doc;
            i.changes = Some(changes);
        });
    }

    /// The tasks of the document, through a desk of the test's own ([`Host::tasks`]).
    pub fn with_tasks(self, desk: Arc<dyn TaskDesk>) -> MemoryHost {
        self.lock().tasks = Some(desk);
        self
    }

    /// What the host says about calling the agent ([`Host::calling`]).
    pub fn set_calling(&self, calling: Option<Calling>) {
        self.change(|i| i.calling = calling);
    }

    /// What the next calls of the person get.
    pub fn answer_calls(&self, answer: Result<(), CallError>) {
        self.lock().answer = answer;
    }

    /// The calls the person made, in order.
    pub fn calls(&self) -> Vec<Call> {
        self.lock().calls.clone()
    }

    /// How often the person stopped the called agent.
    pub fn stops(&self) -> usize {
        self.lock().stops
    }

    pub fn set_conflict(&self, conflict: Option<String>) {
        self.change(|i| i.conflict = conflict);
    }

    /// The folder the document's relative paths start from.
    pub fn with_files_root(self, root: impl Into<PathBuf>) -> MemoryHost {
        self.lock().root = Some(root.into());
        self
    }

    /// CM's look changed (the person picked another theme in CM's Settings).
    pub fn set_look(&self, look: Option<Saved>) {
        self.change(|i| i.look = look);
    }

    /// The page is drawn in the look `f` makes of folio's own ([`Host::restyle`]).
    pub fn set_restyle(&self, f: impl Fn(Look) -> Look + Send + Sync + 'static) {
        self.change(|i| i.restyle = Some(Arc::new(f)));
    }
}

impl Host for MemoryHost {
    fn snapshot(&self) -> Snapshot {
        let i = self.lock();
        Snapshot {
            readiness: i.doc.readiness(&i.policy),
            document: i.doc.clone(),
            agent: i.agent.clone(),
            conflict: i.conflict.clone(),
        }
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.change(|i| {
            let c = apply(&i.doc, op.clone(), &i.policy)?;
            i.doc = c.document.clone();
            i.applied.push(op);
            Ok(c)
        })
    }

    fn watch(&self, notify: Notify) {
        self.lock().watchers.push(notify);
    }

    fn look(&self) -> Option<Saved> {
        self.lock().look.clone()
    }

    fn restyle(&self, look: Look) -> Look {
        let f = self.lock().restyle.clone();
        f.map_or(look, |f| f(look))
    }

    fn files_root(&self) -> Option<PathBuf> {
        self.lock().root.clone()
    }

    fn decision_parts(&self) -> bool {
        self.lock().parts
    }

    fn threads_beside(&self) -> bool {
        self.lock().beside
    }

    fn document_path(&self) -> Option<PathBuf> {
        self.lock().path.clone()
    }

    fn outline(&self) -> bool {
        self.lock().navigation
    }

    fn search(&self) -> bool {
        self.lock().navigation
    }

    fn attention(&self) -> bool {
        self.lock().navigation
    }

    fn instructions(&self) -> bool {
        self.lock().instructions
    }

    fn unfinished(&self) -> Option<Result<Vec<Unfinished>, String>> {
        self.lock().unfinished.clone().map(Ok)
    }

    fn keep_unfinished(&self, item: &Unfinished) -> Result<(), String> {
        let mut i = self.lock();
        if let Some(why) = &i.broken {
            return Err(why.clone());
        }
        let Some(all) = &mut i.unfinished else { return Ok(()) };
        match all.iter_mut().find(|o| o.place == item.place) {
            Some(old) => *old = item.clone(),
            None => all.push(item.clone()),
        }
        Ok(())
    }

    fn discard_unfinished(&self, place: &Place) -> Result<(), String> {
        let mut i = self.lock();
        if let Some(why) = &i.broken {
            return Err(why.clone());
        }
        if let Some(all) = &mut i.unfinished {
            all.retain(|o| o.place != *place);
        }
        Ok(())
    }

    fn changes(&self) -> Option<Result<Vec<BlockChange>, String>> {
        self.lock().changes.clone().map(Ok)
    }

    fn read_changes(&self, read: &[(String, String)]) -> Result<(), String> {
        self.change(|i| {
            let is = |c: &BlockChange| read.iter().any(|(b, v)| *b == c.block && *v == c.version);
            i.changes.iter_mut().for_each(|all| all.retain(|c| !is(c)));
        });
        Ok(())
    }

    fn calling(&self) -> Option<Calling> {
        self.lock().calling.clone()
    }

    fn call_agent(&self, call: &Call) -> Result<(), CallError> {
        let mut i = self.lock();
        i.calls.push(call.clone());
        i.answer.clone()
    }

    fn stop_agent(&self) -> Result<(), String> {
        self.lock().stops += 1;
        Ok(())
    }

    fn tasks(&self) -> Option<Arc<dyn TaskDesk>> {
        self.lock().tasks.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use folio_core::{Kind, MessageKind, ThreadId};

    use super::*;

    #[test]
    fn a_change_by_anyone_reaches_every_watcher() {
        let host = MemoryHost::new(Document::default(), Policy::standalone());
        let n = Arc::new(AtomicUsize::new(0));
        let seen = n.clone();
        host.watch(Arc::new(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        }));
        host.agent_seen(5);
        let refused = host.apply(Op::person(Kind::Reply {
            thread: ThreadId::from_number(1).unwrap(),
            text: "x".into(),
            kind: MessageKind::Question,
        }));
        assert!(refused.is_err());
        assert_eq!(n.load(Ordering::SeqCst), 2);
        assert!(host.applied().is_empty(), "a refused op is not kept");
        assert_eq!(host.snapshot().agent.last_seen, Some(5));
    }
}
