//! The window's host over a file (SPEC §1: `FileHost`): `folio_ui::Host` on the plain
//! functions of [`crate::host`]. It watches the file and folio's own files about it, wherever
//! they are in use ([`Paths::of`]), and tells the window after its own writes. It gives the
//! window CM.app's look from CM's prefs file ([`Prefs`]). A `path:line` in the words opens from
//! the project the file is in ([`files_root`]), and only images of that project show ([`media`]).
//! What the person typed and did not send ([`Shelf`]) and what the agent changed since they read
//! it ([`changes`]) it keeps beside the event log.

pub mod media;
pub mod share;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use folio_core::markdown::{Checklist, Include, LostChoice};
use folio_core::{
    BlockChange, BlockHistory, Changes, Document, Error, MessageId, Op, Preview, Revert, Selected, Stopped,
};
use folio_look::Saved;
use folio_ui::{
    AgentStatus, Applied, CompletionDesk, Host, ImageFiles, NotificationDesk, Notify, PickWork, Place, Rewriting,
    ShareDesk, Snapshot, TaskDesk, Unfinished, Working,
};
#[cfg(unix)]
use folio_ui::{Call, CallError, Calling};
use notify::{RecursiveMode, Watcher};
#[cfg(unix)]
use std::fs::File;

#[cfg(unix)]
use crate::host::call::Calls;
pub use crate::host::files_root;
use crate::host::share::Share;
use crate::host::store::{self, Record, Store};
use crate::host::tasks::desk::WindowDesk;
use crate::host::unfinished::Shelf;
use crate::host::{self, DocFile, Event, HostError, Paths, annotations, changes, copy, events, picks, revert, status};

/// How often the window looks whether a file changed: a stat of a few files. FSEvents does
/// not reach every process (sandboxes, temp folders).
const LOOK: Duration = Duration::from_millis(300);
/// How often a window tries to move the files an older folio left, in looks: every 30 seconds.
const MOVE: u32 = 100;

/// One Markdown file as the window's document.
pub struct FileHost {
    file: DocFile,
    shelf: Shelf,
    watchers: Arc<Mutex<Vec<Notify>>>,
    /// The document itself is watched.
    watches: AtomicBool,
    prefs: Prefs,
    /// The tasks of the document; `None`: this window makes none.
    tasks: Option<WindowDesk>,
    /// Access from other devices; `None`: this window has no controls for it.
    share: Option<Share>,
    /// Notifications and the badge; `None`: this window has none.
    notifications: Option<Arc<dyn NotificationDesk>>,
    /// The panel after Done; `None`: this window ends with none.
    completion: Option<Arc<dyn CompletionDesk>>,
    /// How to call the agent; `None`: this window does not.
    #[cfg(unix)]
    calls: Option<Calls>,
    /// Says that this window is open, once the document has an agent.
    #[cfg(unix)]
    open: Mutex<Option<File>>,
}

/// When a file changed last, and its length: a new stamp means read it again.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Everything the window draws from, as it is now; `run` is the record of a called agent. Not the
/// note of what the person types: a write at each edit would load the document again.
fn stamps(file: &DocFile, run: Option<&Path>) -> (Paths, [Stamp; 2], [Stamp; 6], Vec<PathBuf>) {
    store::steady(file, |p| {
        let own = [
            p.events(),
            p.status(),
            p.changes(),
            p.history(),
            p.tasks(),
            p.annotations(),
        ];
        let own = own.map(|p| stamp(&p));
        (p.clone(), [stamp(&p.file), run.and_then(stamp)], own, p.conflicts())
    })
}

/// CM.app's look, read from its prefs file (read only) when that changes.
#[derive(Default)]
pub(crate) struct Prefs {
    path: Option<PathBuf>,
    read: Mutex<Option<(Stamp, Option<Saved>)>>,
    watcher: Mutex<Option<notify::PollWatcher>>,
}

impl Prefs {
    pub fn new(path: Option<PathBuf>) -> Prefs {
        Prefs {
            path,
            ..Prefs::default()
        }
    }

    pub fn look(&self) -> Option<Saved> {
        let prefs = self.path.as_deref()?;
        let now = stamp(prefs);
        let mut read = self.read.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, look)) = read.as_ref()
            && *at == now
        {
            return look.clone();
        }
        let look = folio_look::saved::read_file(prefs);
        *read = Some((now, look.clone()));
        look
    }

    /// Calls `tell` whenever the file changes.
    pub fn watch(&self, tell: impl Fn() + Send + 'static) {
        let watcher = self.path.as_deref().and_then(|p| prefs_watcher(p, tell));
        *self.watcher.lock().unwrap_or_else(|p| p.into_inner()) = watcher;
    }
}

impl FileHost {
    /// A host with no CM look: the window draws CM's defaults.
    pub fn new(file: &DocFile) -> FileHost {
        FileHost {
            file: file.clone(),
            shelf: Shelf::of(file),
            watchers: Arc::default(),
            watches: AtomicBool::new(false),
            prefs: Prefs::default(),
            tasks: None,
            share: None,
            notifications: None,
            completion: None,
            #[cfg(unix)]
            calls: None,
            #[cfg(unix)]
            open: Mutex::new(None),
        }
    }

    /// The person may call the agent of the document from this window.
    #[cfg(unix)]
    pub fn with_calls(mut self, calls: Option<Calls>) -> FileHost {
        self.calls = calls;
        self
    }

    /// The person may make tasks of the finished document in this window.
    pub fn with_tasks(mut self, desk: WindowDesk) -> FileHost {
        self.tasks = Some(desk);
        self
    }

    /// The person may open the document from their other devices.
    pub fn with_share(mut self, share: Share) -> FileHost {
        self.share = Some(share);
        self
    }

    /// The window tells the person what the agent did while they were elsewhere, through `desk`.
    pub fn with_notifications(mut self, desk: Arc<dyn NotificationDesk>) -> FileHost {
        self.notifications = Some(desk);
        self
    }

    /// What shows the panel when this window ends with Done.
    pub fn with_completion(mut self, desk: Option<Arc<dyn CompletionDesk>>) -> FileHost {
        self.completion = desk;
        self
    }

    /// A called agent waits for new questions only while a window is open: this one says so.
    #[cfg(unix)]
    fn stand_open(&self) {
        let mut open = self.open.lock().unwrap_or_else(|p| p.into_inner());
        if let (None, Some(c)) = (open.as_ref(), &self.calls) {
            *open = c.window(&self.file);
        }
    }

    /// Follows the look kept in this prefs file of CM.app ([`folio_look::cm_prefs_path`]);
    /// a missing file gives CM's defaults until it comes.
    pub fn with_prefs(mut self, prefs: Option<PathBuf>) -> FileHost {
        self.prefs = Prefs::new(prefs);
        self
    }

    /// Keeps the unfinished input through `shelf` (tests give one whose writes fail).
    pub fn with_shelf(mut self, shelf: Shelf) -> FileHost {
        self.shelf = shelf;
        self
    }

    fn tell(watchers: &Mutex<Vec<Notify>>) {
        let all = watchers.lock().map(|w| w.clone()).unwrap_or_default();
        all.iter().for_each(|w| w());
    }
}

/// The agent's status as the window shows it: the status file, with the times of the
/// person's questions and choices from the event log. Reading it writes nothing.
pub(crate) fn agent_status(paths: &Paths, doc: &Document) -> AgentStatus {
    let s = status::read(paths);
    let log = events::read(&paths.events());
    let asked = |e: &Event| Some((e.message.clone()?, e.at));
    let picks = picks::current(doc, &log).into_iter().filter_map(|e| {
        let block = e.block.clone()?;
        // After an undo there may be no choice of the person to say anything about.
        doc.block(&block).filter(|b| picks::chosen_by_person(b))?;
        let p = s.progress(&block, e.id);
        let work = p.and_then(|p| p.work.clone()).map(|w| Rewriting {
            blocks: w.blocks,
            note: w.note,
            at: w.at,
        });
        let pick = PickWork {
            at: e.at,
            acked: p.map(|p| p.acked),
            work,
            completed: p.and_then(|p| p.completed),
            needs: picks::needs(doc, &s, &block),
        };
        Some((block, pick))
    });
    AgentStatus {
        picks: picks.collect(),
        asked: log.iter().filter_map(asked).collect(),
        last_seen: s.watcher.as_ref().map(|w| w.at),
        since: s.watcher.as_ref().map(|w| w.since),
        stopped: s.watcher.as_ref().is_some_and(|w| w.stopped),
        active: s.active,
        working: s
            .working
            .into_iter()
            .filter_map(|(id, w)| {
                let id = id.parse::<MessageId>().ok()?;
                Some((id, Working { note: w.note, at: w.at }))
            })
            .collect(),
    }
}

fn applied(a: host::Applied) -> Applied {
    Applied {
        changes: a.changes,
        action: a.action,
        unsaved: a.unsaved,
    }
}

impl Host for FileHost {
    fn snapshot(&self) -> Snapshot {
        let conflict = newest_copy(&self.file).map(|p| p.display().to_string());
        let agent = |doc: &Document| store::steady(&self.file, |p| agent_status(p, doc));
        match host::load(&self.file) {
            Ok(s) => Snapshot {
                agent: agent(s.document()),
                readiness: s.readiness.clone(),
                document: titled(&self.file, s.into_document()),
                conflict,
            },
            Err(e) => Snapshot {
                conflict: Some(e.to_string()),
                agent: agent(&Document::default()),
                ..Snapshot::default()
            },
        }
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.act(op).map(|a| a.changes)
    }

    /// Of ordinary Markdown there is none: its text is not folio's to put back.
    fn history(&self) -> bool {
        !annotations::ordinary(&self.file)
    }

    fn block_history(&self, block: &str) -> BlockHistory {
        host::history::of_block(&self.file, block, host::now())
    }

    fn act(&self, op: Op) -> Result<Applied, Error> {
        let out = host::apply(&self.file, op, host::now());
        FileHost::tell(&self.watchers);
        out.map(applied).map_err(HostError::into_core)
    }

    fn preview(&self, r: &Revert) -> Result<Preview, Stopped> {
        revert::preview(&self.file, r)
    }

    fn revert(&self, r: &Revert, seen: &Preview) -> Result<Applied, Stopped> {
        let out = revert::revert(&self.file, r, seen, host::now());
        FileHost::tell(&self.watchers);
        out.map(applied)
    }

    fn utc_offset(&self, at: i64) -> i32 {
        let at = jiff::Timestamp::from_second(at).unwrap_or_default();
        jiff::tz::TimeZone::system().to_offset(at).seconds()
    }

    fn files_root(&self) -> Option<PathBuf> {
        files_root(self.file.given())
    }

    fn decision_parts(&self) -> bool {
        true
    }

    fn code_media(&self) -> bool {
        true
    }

    fn image_files(&self) -> Option<Arc<dyn ImageFiles>> {
        Some(Arc::new(media::ProjectImages::of(self.file.given())))
    }

    fn threads_beside(&self) -> bool {
        true
    }

    fn sharing(&self) -> Option<Arc<dyn ShareDesk>> {
        let share = self.share.clone()?;
        Some(Arc::new(share::FileSharing::new(share, &self.file)))
    }

    fn notifications(&self) -> Option<Arc<dyn NotificationDesk>> {
        self.notifications.clone()
    }

    fn completion(&self) -> Option<Arc<dyn CompletionDesk>> {
        self.completion.clone()
    }

    fn document_path(&self) -> Option<PathBuf> {
        Some(self.file.to_path_buf())
    }

    fn outline(&self) -> bool {
        true
    }

    fn search(&self) -> bool {
        true
    }

    fn attention(&self) -> bool {
        true
    }

    fn wide_quotes(&self) -> bool {
        true
    }

    fn instructions(&self) -> bool {
        true
    }

    fn unfinished(&self) -> Option<Result<Vec<Unfinished>, String>> {
        Some(self.shelf.read().map_err(|e| e.to_string()))
    }

    fn keep_unfinished(&self, item: &Unfinished) -> Result<(), String> {
        self.shelf.keep(item).map_err(|e| e.to_string())
    }

    fn unfinished_selections(&self) -> Vec<(Place, Selected)> {
        self.shelf.selections().unwrap_or_default()
    }

    fn keep_selection(&self, place: &Place, selected: Option<&Selected>) -> Result<(), String> {
        self.shelf.select(place, selected).map_err(|e| e.to_string())
    }

    fn discard_unfinished(&self, place: &Place) -> Result<(), String> {
        self.shelf.discard(place).map_err(|e| e.to_string())
    }

    fn changes(&self) -> Option<Result<Vec<BlockChange>, String>> {
        Some(changes::list(&self.file).map_err(|e| e.to_string()))
    }

    fn read_changes(&self, read: &[(String, String)]) -> Result<(), String> {
        let out = changes::acknowledge(&self.file, read);
        FileHost::tell(&self.watchers);
        out.map_err(|e| e.to_string())
    }

    #[cfg(unix)]
    fn calling(&self) -> Option<Calling> {
        self.stand_open();
        Some(self.calls.as_ref()?.calling(&self.file))
    }

    #[cfg(unix)]
    fn call_agent(&self, call: &Call) -> Result<(), CallError> {
        self.stand_open();
        let out = self.calls.as_ref().map(|c| c.call(&self.file, call));
        FileHost::tell(&self.watchers);
        out.unwrap_or(Err(CallError::Answering))
    }

    #[cfg(unix)]
    fn stop_agent(&self) -> Result<(), String> {
        let out = self.calls.as_ref().map(|c| c.stop(&self.file));
        out.unwrap_or(Ok(())).map_err(|e| e.to_string())
    }

    fn tasks(&self) -> Option<Arc<dyn TaskDesk>> {
        let desk = self.tasks.clone()?;
        Some(Arc::new(desk))
    }

    fn text_edits(&self) -> bool {
        !annotations::ordinary(&self.file)
    }

    fn checklists(&self) -> Vec<Checklist> {
        // Why a file cannot be read is on top of the page already.
        annotations::checklists(&self.file).unwrap_or_default()
    }

    fn make_decision(&self, list: &Checklist, pick: Option<usize>) -> Result<(), String> {
        let out = annotations::agree(&self.file, list, pick);
        FileHost::tell(&self.watchers);
        out.map_err(|e| e.to_string())
    }

    fn lost_choices(&self) -> Vec<LostChoice> {
        annotations::lost_choices(&self.file).unwrap_or_default()
    }

    fn clean_copy(&self) -> Option<PathBuf> {
        Some(copy::free_name(&self.file))
    }

    fn save_clean_copy(&self, to: &Path, with: Include) -> Result<(), String> {
        copy::export(&self.file, to, with)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn look(&self) -> Option<Saved> {
        self.prefs.look()
    }

    fn watch(&self, notify: Notify) {
        if let Ok(mut w) = self.watchers.lock() {
            w.push(notify);
        }
        if self.watches.swap(true, Ordering::SeqCst) {
            return;
        }
        let watchers = self.watchers.clone();
        self.prefs.watch(move || FileHost::tell(&watchers));
        // It ends with the host.
        let watchers = Arc::downgrade(&self.watchers);
        let file = self.file.clone();
        let run = file.home().place(&file).map(|p| p.run()).ok();
        let mut last = stamps(&file, run.as_deref());
        std::thread::spawn(move || {
            for n in 1u32.. {
                std::thread::sleep(LOOK);
                let Some(watchers) = watchers.upgrade() else { return };
                if n.is_multiple_of(MOVE) && Record::read(&file).store == Some(Store::Adjacent) {
                    // Only when nobody else has a use for them; else it stays as it is.
                    let _ = store::lock(&file, host::now());
                }
                let now = stamps(&file, run.as_deref());
                if now != last {
                    last = now;
                    FileHost::tell(&watchers);
                }
            }
        });
    }
}

/// `doc` as the window shows it: ordinary Markdown with no title has the name of its file.
pub(crate) fn titled(file: &DocFile, mut doc: Document) -> Document {
    if doc.meta.title.is_none() && annotations::ordinary(file) {
        doc.meta.title = file.file_name().map(|n| n.to_string_lossy().into_owned());
    }
    doc
}

/// The newest copy folio put aside for this document: a conflict file, or a history that went
/// another way.
fn newest_copy(file: &DocFile) -> Option<PathBuf> {
    let at = |p: &PathBuf| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (_, at) = name.split_once("conflict-").or_else(|| name.split_once('-'))?;
        Some(at.to_string())
    };
    let mut all = store::steady(file, Paths::conflicts);
    all.extend(Record::read(file).kept(file));
    all.into_iter().max_by_key(at)
}

/// Watches CM's prefs file: its folder (CM replaces the file by a rename), by its contents (a
/// poll compares times in whole seconds; the person may switch twice in one). A CM installed
/// later is not seen until the window opens again.
fn prefs_watcher(prefs: &Path, tell: impl Fn() + Send + 'static) -> Option<notify::PollWatcher> {
    let dir = std::fs::canonicalize(prefs.parent()?).ok()?;
    let file = prefs.to_path_buf();
    let handler = move |res: notify::Result<notify::Event>| {
        if res.is_ok_and(|e| e.paths.iter().any(|p| same_file(p, &file))) {
            tell();
        }
    };
    let config = notify::Config::default()
        .with_poll_interval(Duration::from_millis(500))
        .with_compare_contents(true);
    let mut w = notify::PollWatcher::new(handler, config).ok()?;
    w.watch(&dir, RecursiveMode::NonRecursive).ok()?;
    Some(w)
}

/// The same file by its name and its folder's name (the watcher may report another path to
/// the same folder: /private/var for /var).
fn same_file(a: &Path, b: &Path) -> bool {
    a.file_name() == b.file_name() && a.parent().and_then(Path::file_name) == b.parent().and_then(Path::file_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Home;
    use crate::host::home::Platform;

    #[test]
    fn a_file_keeps_instructions() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::new(tmp.path(), None, Platform::HERE).unwrap();
        let doc = home.doc(&tmp.path().join("plan.md")).unwrap();
        assert!(FileHost::new(&doc).instructions());
    }
}
