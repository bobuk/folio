//! A host in memory ([`MemoryHost`]): the document and all that a test, the demo or an embedding
//! app's preview says about it, with no files.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use folio_core::{
    Action, Author, BlockChange, BlockHistory, Changes, Document, DoneHistory, Error, Kept, Kind, MessageId, Op,
    Policy, Preview, Reaction, Revert, Stopped, apply, preview,
};
use folio_look::Saved;

use crate::call::{Call, CallError, Calling};
use crate::host::{AgentStatus, Applied, Host, Notify, Snapshot, Working};
use crate::look::Look;
use crate::media::image::ImageFiles;
use crate::notifications::NotificationDesk;
use crate::tasks::TaskDesk;
use crate::unfinished::{Place, Unfinished};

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
    code_media: bool,
    images: Option<Arc<dyn ImageFiles>>,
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
    notifications: Option<Arc<dyn NotificationDesk>>,
    /// Why the document cannot be read now.
    unreadable: Option<String>,
    /// `None`: this host keeps no history.
    history: Option<History>,
    done_history: Option<DoneHistory>,
    applied: Vec<Op>,
    watchers: Vec<Notify>,
}

/// The history of a host in memory: what the test gave, and what the window asked.
#[derive(Default)]
struct History {
    versions: BTreeMap<String, BlockHistory>,
    reactions: Vec<Reaction>,
    kept: Vec<Kept>,
    unsaved: Option<String>,
    previews: Vec<Revert>,
    reverts: Vec<(Revert, Preview)>,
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
                code_media: false,
                images: None,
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
                notifications: None,
                unreadable: None,
                history: None,
                done_history: None,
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

    /// Code in colour and diagrams ([`Host::code_media`]).
    pub fn with_code_media(self) -> MemoryHost {
        self.lock().code_media = true;
        self
    }

    /// Code in colour, diagrams and the images `files` gives ([`Host::image_files`]).
    pub fn with_images(self, files: Arc<dyn ImageFiles>) -> MemoryHost {
        self.lock().images = Some(files);
        self.with_code_media()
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

    /// Notifications through a desk of the test's own ([`Host::notifications`]).
    pub fn with_notifications(self, desk: Arc<dyn NotificationDesk>) -> MemoryHost {
        self.lock().notifications = Some(desk);
        self
    }

    /// From now on the document cannot be read, for this reason, or can again.
    pub fn set_unreadable(&self, why: Option<&str>) {
        self.change(|i| i.unreadable = why.map(str::to_owned));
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

    /// The host has the versions the test gives, and takes actions back ([`Host::history`]).
    pub fn with_history(self) -> MemoryHost {
        self.lock().history = Some(History::default());
        self
    }

    fn with<T: Default>(&self, f: impl FnOnce(&mut History) -> T) -> T {
        self.change(|i| i.history.as_mut().map(f).unwrap_or_default())
    }

    /// The saved versions of `block`.
    pub fn set_history(&self, block: &str, history: BlockHistory) {
        self.with(|h| h.versions.insert(block.to_owned(), history));
    }

    /// What the agent did about every action from now on ([`Preview::reactions`]).
    pub fn react(&self, reactions: Vec<Reaction>, kept: Vec<Kept>) {
        self.with(|h| (h.reactions, h.kept) = (reactions, kept));
    }

    /// From now on the versions cannot be saved, for this reason.
    pub fn break_history(&self, why: Option<&str>) {
        self.with(|h| h.unsaved = why.map(str::to_owned));
    }

    /// The previews the window asked for, in order.
    pub fn previews(&self) -> Vec<Revert> {
        self.with_quiet(|h| h.previews.clone())
    }

    /// The restores and undos the person confirmed, with what they saw, in order.
    pub fn reverts(&self) -> Vec<(Revert, Preview)> {
        self.with_quiet(|h| h.reverts.clone())
    }

    fn with_quiet<T: Default>(&self, f: impl FnOnce(&mut History) -> T) -> T {
        self.lock().history.as_mut().map(f).unwrap_or_default()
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

impl Inner {
    /// The op of `r` and what it would do now.
    fn plan(&self, r: &Revert) -> Result<(Op, Preview), Stopped> {
        let doc = &self.doc;
        let refused = |message: &str| {
            Stopped::Refused(Error::Refused {
                rule: "history",
                message: message.into(),
            })
        };
        let h = self
            .history
            .as_ref()
            .ok_or_else(|| refused("this host keeps no history"))?;
        let kind = match r {
            Revert::Restore { block, version } => {
                let all = h.versions.get(block).into_iter().flat_map(|h| &h.versions);
                let words = all.into_iter().find(|v| v.id == *version).and_then(|v| v.words.clone());
                let at = doc.block(block).map(|b| b.content_version());
                let (Some(words), Some(base)) = (words, at) else {
                    return Err(Stopped::Refused(Error::Refused {
                        rule: "restore.gone",
                        message: "the version is not kept any more".into(),
                    }));
                };
                Kind::Restore {
                    block: block.clone(),
                    base,
                    words,
                    version: *version,
                    stale: Vec::new(),
                }
            }
            Revert::Undo(a) => Kind::Undo {
                action: a.clone(),
                settled: a.settles(doc),
            },
        };
        let op = Op::person(kind);
        let mut p = preview(doc, op.clone(), &self.policy).map_err(|e| Stopped::by(e, r, doc))?;
        if matches!(r, Revert::Undo(_)) {
            (p.reactions, p.kept) = (h.reactions.clone(), h.kept.clone());
        }
        Ok((op, p))
    }

    fn apply(&mut self, op: Op) -> Result<Applied, Error> {
        let c = apply(&self.doc, op.clone(), &self.policy)?;
        let action = (op.by == Author::Person).then(|| Action::of(&self.doc, &c.document, &op.kind));
        if self.policy.person_edits_done {
            self.done_history = DoneHistory::after(self.done_history.as_ref(), &self.doc, &c);
        }
        self.doc = c.document.clone();
        self.applied.push(op);
        let kept = self.history.as_ref();
        Ok(Applied {
            changes: c,
            action: action.flatten().filter(|_| kept.is_some()).map(|mut a| {
                a.id = self.applied.len() as u64;
                a
            }),
            unsaved: kept.and_then(|h| h.unsaved.clone()),
        })
    }
}

impl Host for MemoryHost {
    fn snapshot(&self) -> Snapshot {
        let i = self.lock();
        if i.unreadable.is_some() {
            return Snapshot {
                conflict: i.unreadable.clone(),
                ..Snapshot::default()
            };
        }
        Snapshot {
            readiness: i.doc.readiness(&i.policy),
            document: i.doc.clone(),
            agent: i.agent.clone(),
            conflict: i.conflict.clone(),
        }
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.act(op).map(|a| a.changes)
    }

    fn act(&self, op: Op) -> Result<Applied, Error> {
        self.change(|i| i.apply(op))
    }

    fn history(&self) -> bool {
        self.lock().history.is_some()
    }

    fn edits_done(&self) -> bool {
        self.lock().policy.person_edits_done
    }

    fn done_history(&self) -> Option<DoneHistory> {
        self.lock().done_history.clone()
    }

    fn block_history(&self, block: &str) -> BlockHistory {
        self.with_quiet(|h| h.versions.get(block).cloned().unwrap_or_default())
    }

    fn preview(&self, r: &Revert) -> Result<Preview, Stopped> {
        self.with_quiet(|h| h.previews.push(r.clone()));
        self.lock().plan(r).map(|(_, p)| p)
    }

    fn revert(&self, r: &Revert, seen: &Preview) -> Result<Applied, Stopped> {
        self.with_quiet(|h| h.reverts.push((r.clone(), seen.clone())));
        self.change(|i| {
            let (op, now) = i.plan(r)?;
            if !seen.still(&now) {
                return Err(Stopped::Moved(Box::new(now)));
            }
            i.apply(op).map_err(Stopped::Refused)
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

    fn code_media(&self) -> bool {
        self.lock().code_media
    }

    fn image_files(&self) -> Option<Arc<dyn ImageFiles>> {
        self.lock().images.clone()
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

    fn notifications(&self) -> Option<Arc<dyn NotificationDesk>> {
        self.lock().notifications.clone()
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
