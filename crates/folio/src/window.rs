//! The window's host over a file (SPEC §1: `FileHost`): `folio_ui::Host` on the plain
//! functions of [`crate::host`]. It watches the file, its `.folio/` folder (events, status,
//! conflicts) and tells the window after its own writes. It gives the window CM.app's look
//! from CM's prefs file (read only) and watches that file too, so the window restyles when the
//! person picks another theme in CM's Settings. A `path:line` in the words opens from the
//! project the file is in ([`files_root`]), and only images of that project show ([`media`]).
//! What the person typed and did not send it keeps in `.folio/` ([`Shelf`]), and what the agent
//! changed since they read it ([`changes`]).

pub mod media;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use std::time::SystemTime;

use folio_core::{BlockChange, BlockHistory, Changes, Document, Error, MessageId, Op, Preview, Revert, Stopped};
use folio_look::Saved;
use folio_ui::{
    AgentStatus, Applied, Host, ImageFiles, Notify, PickWork, Place, Rewriting, Snapshot, TaskDesk, Unfinished, Working,
};
#[cfg(unix)]
use folio_ui::{Call, CallError, Calling};
use notify::{RecursiveMode, Watcher};
#[cfg(unix)]
use std::fs::File;

#[cfg(unix)]
use crate::host::call::Calls;
pub use crate::host::files_root;
use crate::host::tasks::desk::WindowDesk;
use crate::host::unfinished::Shelf;
use crate::host::{self, Event, HostError, Paths, changes, events, picks, revert, status};

/// One Markdown file as the window's document.
pub struct FileHost {
    path: PathBuf,
    paths: Paths,
    shelf: Shelf,
    watchers: Arc<Mutex<Vec<Notify>>>,
    watcher: Mutex<Vec<notify::PollWatcher>>,
    /// The document itself is watched.
    watches: AtomicBool,
    /// CM.app's prefs file, and the look read from it with the file's stamp.
    prefs: Option<PathBuf>,
    read: Mutex<Option<(Stamp, Option<Saved>)>>,
    /// The tasks of the document; `None`: this window makes none.
    tasks: Option<WindowDesk>,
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

impl FileHost {
    /// A host with no CM look: the window draws CM's defaults.
    pub fn new(path: &Path) -> FileHost {
        FileHost {
            path: path.to_path_buf(),
            paths: Paths::of(path),
            shelf: Shelf::of(path),
            watchers: Arc::default(),
            watcher: Mutex::new(Vec::new()),
            watches: AtomicBool::new(false),
            prefs: None,
            read: Mutex::new(None),
            tasks: None,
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

    /// A called agent waits for new questions only while a window is open: this one says so.
    #[cfg(unix)]
    fn stand_open(&self) {
        let mut open = self.open.lock().unwrap_or_else(|p| p.into_inner());
        if let (None, Some(c)) = (open.as_ref(), &self.calls) {
            *open = c.window(&self.path);
            let run = c.home.place(&self.path).map(|p| p.run());
            if let (true, Ok(run)) = (open.is_some(), run) {
                let w = one_file_watcher(&run, self.watchers.clone());
                self.watcher.lock().unwrap_or_else(|p| p.into_inner()).extend(w);
            }
        }
    }

    /// Follows the look kept in this prefs file of CM.app ([`folio_look::cm_prefs_path`]);
    /// a missing file gives CM's defaults until it comes.
    pub fn with_prefs(mut self, prefs: Option<PathBuf>) -> FileHost {
        self.prefs = prefs;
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
        let conflict = self.paths.conflicts().last().map(|p| p.display().to_string());
        match host::load(&self.path) {
            Ok(s) => Snapshot {
                agent: agent_status(&self.paths, s.document()),
                readiness: s.readiness.clone(),
                document: s.into_document(),
                conflict,
            },
            Err(e) => Snapshot {
                conflict: Some(e.to_string()),
                agent: agent_status(&self.paths, &Document::default()),
                ..Snapshot::default()
            },
        }
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.act(op).map(|a| a.changes)
    }

    fn history(&self) -> bool {
        true
    }

    fn block_history(&self, block: &str) -> BlockHistory {
        host::history::of_block(&self.path, block, host::now())
    }

    fn act(&self, op: Op) -> Result<Applied, Error> {
        let out = host::apply(&self.path, op, host::now());
        FileHost::tell(&self.watchers);
        out.map(applied).map_err(HostError::into_core)
    }

    fn preview(&self, r: &Revert) -> Result<Preview, Stopped> {
        revert::preview(&self.path, r)
    }

    fn revert(&self, r: &Revert, seen: &Preview) -> Result<Applied, Stopped> {
        let out = revert::revert(&self.path, r, seen, host::now());
        FileHost::tell(&self.watchers);
        out.map(applied)
    }

    fn utc_offset(&self, at: i64) -> i32 {
        let at = jiff::Timestamp::from_second(at).unwrap_or_default();
        jiff::tz::TimeZone::system().to_offset(at).seconds()
    }

    fn files_root(&self) -> Option<PathBuf> {
        files_root(&self.paths.file)
    }

    fn decision_parts(&self) -> bool {
        true
    }

    fn code_media(&self) -> bool {
        true
    }

    fn image_files(&self) -> Option<Arc<dyn ImageFiles>> {
        Some(Arc::new(media::ProjectImages::of(&self.paths.file)))
    }

    fn threads_beside(&self) -> bool {
        true
    }

    fn document_path(&self) -> Option<PathBuf> {
        Some(self.paths.file.clone())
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

    fn instructions(&self) -> bool {
        true
    }

    fn unfinished(&self) -> Option<Result<Vec<Unfinished>, String>> {
        Some(self.shelf.read().map_err(|e| e.to_string()))
    }

    fn keep_unfinished(&self, item: &Unfinished) -> Result<(), String> {
        self.shelf.keep(item).map_err(|e| e.to_string())
    }

    fn discard_unfinished(&self, place: &Place) -> Result<(), String> {
        self.shelf.discard(place).map_err(|e| e.to_string())
    }

    fn changes(&self) -> Option<Result<Vec<BlockChange>, String>> {
        Some(changes::list(&self.path).map_err(|e| e.to_string()))
    }

    fn read_changes(&self, read: &[(String, String)]) -> Result<(), String> {
        let out = changes::acknowledge(&self.path, read);
        FileHost::tell(&self.watchers);
        out.map_err(|e| e.to_string())
    }

    #[cfg(unix)]
    fn calling(&self) -> Option<Calling> {
        self.stand_open();
        Some(self.calls.as_ref()?.calling(&self.path))
    }

    #[cfg(unix)]
    fn call_agent(&self, call: &Call) -> Result<(), CallError> {
        self.stand_open();
        let out = self.calls.as_ref().map(|c| c.call(&self.path, call));
        FileHost::tell(&self.watchers);
        out.unwrap_or(Err(CallError::Answering))
    }

    #[cfg(unix)]
    fn stop_agent(&self) -> Result<(), String> {
        let out = self.calls.as_ref().map(|c| c.stop(&self.path));
        out.unwrap_or(Ok(())).map_err(|e| e.to_string())
    }

    fn tasks(&self) -> Option<Arc<dyn TaskDesk>> {
        let desk = self.tasks.clone()?;
        Some(Arc::new(desk))
    }

    fn look(&self) -> Option<Saved> {
        let prefs = self.prefs.as_deref()?;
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

    fn watch(&self, notify: Notify) {
        if let Ok(mut w) = self.watchers.lock() {
            w.push(notify);
        }
        if self.watches.swap(true, Ordering::SeqCst) {
            return;
        }
        let mut slot = self.watcher.lock().unwrap_or_else(|p| p.into_inner());
        let watchers = self.watchers.clone();
        // By names: the watcher may report the folder by another path (/private/var).
        let file = self.paths.file.file_name().map(|n| n.to_os_string());
        let name = self.paths.name.clone();
        // The window's own notes: a write at each edit would load the document again.
        let notes = self.paths.unfinished().file_name().map(|n| n.to_os_string());
        let ours = move |p: &Path| {
            p.file_name().map(|n| n.to_os_string()) == file
                || (p.parent().and_then(Path::file_name).is_some_and(|d| d == ".folio")
                    && p.file_name() != notes.as_deref()
                    && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&name)))
        };
        let tell = watchers.clone();
        let handler = move |res: notify::Result<notify::Event>| {
            if res.is_ok_and(|e| e.paths.iter().any(|p| ours(p))) {
                FileHost::tell(&tell);
            }
        };
        // Polling: FSEvents does not reach every process (sandboxes, temp folders); a stat of
        // a few files three times a second does.
        let config = notify::Config::default().with_poll_interval(Duration::from_millis(300));
        let Ok(mut w) = notify::PollWatcher::new(handler, config) else {
            return;
        };
        let _ = std::fs::create_dir_all(&self.paths.dir);
        // The watcher compares real paths (/private/var, not /var).
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        if let Some(parent) = self.paths.file.parent() {
            let _ = w.watch(&real(parent), RecursiveMode::NonRecursive);
        }
        let _ = w.watch(&real(&self.paths.dir), RecursiveMode::NonRecursive);
        slot.push(w);
        if let Some(w) = self.prefs.as_deref().and_then(|p| one_file_watcher(p, watchers)) {
            slot.push(w);
        }
    }
}

/// Watches one file, CM's prefs or the record of a called agent: its folder (the file is replaced
/// by a rename), by its contents (a poll compares times in whole seconds; the person may switch
/// twice in one). A CM installed later is not seen until the window opens again.
fn one_file_watcher(prefs: &Path, watchers: Arc<Mutex<Vec<Notify>>>) -> Option<notify::PollWatcher> {
    let dir = std::fs::canonicalize(prefs.parent()?).ok()?;
    let file = prefs.to_path_buf();
    let handler = move |res: notify::Result<notify::Event>| {
        if res.is_ok_and(|e| e.paths.iter().any(|p| same_file(p, &file))) {
            FileHost::tell(&watchers);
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

    #[test]
    fn a_file_keeps_instructions() {
        assert!(FileHost::new(Path::new("plan.md")).instructions());
    }

    #[test]
    fn relative_paths_start_from_the_nearest_project_of_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let plans = tmp.path().join("app/docs/plans");
        std::fs::create_dir_all(&plans).unwrap();
        std::fs::create_dir(tmp.path().join(".git")).unwrap();
        let file = plans.join("plan.md");
        assert_eq!(files_root(&file), Some(tmp.path().to_path_buf()));
        std::fs::create_dir(tmp.path().join("app/.jj")).unwrap();
        assert_eq!(
            files_root(&file),
            Some(tmp.path().join("app")),
            "not the nearest project"
        );
    }
}
