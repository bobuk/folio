//! The window's host over a file (SPEC §1: `FileHost`): `folio_ui::Host` on the plain
//! functions of [`crate::host`]. It watches the file, its `.folio/` folder (events, status,
//! conflicts) and tells the window after its own writes.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use folio_core::{Changes, Error, MessageId, Op};
use folio_ui::{AgentStatus, Host, Notify, Snapshot, Working};
use notify::{RecursiveMode, Watcher};

use crate::host::{self, HostError, Paths, status};

/// One Markdown file as the window's document.
pub struct FileHost {
    path: PathBuf,
    paths: Paths,
    watchers: Arc<Mutex<Vec<Notify>>>,
    watcher: Mutex<Option<notify::PollWatcher>>,
}

impl FileHost {
    pub fn new(path: &Path) -> FileHost {
        FileHost {
            path: path.to_path_buf(),
            paths: Paths::of(path),
            watchers: Arc::default(),
            watcher: Mutex::new(None),
        }
    }

    fn tell(watchers: &Mutex<Vec<Notify>>) {
        let all = watchers.lock().map(|w| w.clone()).unwrap_or_default();
        all.iter().for_each(|w| w());
    }

    /// The agent's status as the window shows it.
    pub fn agent(&self) -> AgentStatus {
        let s = status::read(&self.paths);
        AgentStatus {
            working: s
                .working
                .into_iter()
                .filter_map(|(id, w)| {
                    let id = id.parse::<MessageId>().ok()?;
                    Some((id, Working { note: w.note, at: w.at }))
                })
                .collect(),
            last_seen: s.last_seen,
        }
    }
}

/// A host refusal in the window's words: core errors as they are, the rest as refusals.
fn to_core(e: HostError) -> Error {
    match e {
        HostError::Core(e) => e,
        other => Error::Refused {
            rule: "file",
            message: other.to_string(),
        },
    }
}

impl Host for FileHost {
    fn snapshot(&self) -> Snapshot {
        let conflict = self.paths.conflicts().last().map(|p| p.display().to_string());
        match host::load(&self.path) {
            Ok(s) => Snapshot {
                document: s.parsed.doc,
                readiness: s.readiness,
                agent: self.agent(),
                conflict,
            },
            Err(e) => Snapshot {
                conflict: Some(e.to_string()),
                agent: self.agent(),
                ..Snapshot::default()
            },
        }
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        let out = host::apply(&self.path, op, host::now());
        FileHost::tell(&self.watchers);
        out.map(|a| a.changes).map_err(to_core)
    }

    fn watch(&self, notify: Notify) {
        if let Ok(mut w) = self.watchers.lock() {
            w.push(notify);
        }
        let mut slot = self.watcher.lock().unwrap_or_else(|p| p.into_inner());
        if slot.is_some() {
            return;
        }
        let watchers = self.watchers.clone();
        // By names: the watcher may report the folder by another path (/private/var).
        let file = self.paths.file.file_name().map(|n| n.to_os_string());
        let name = self.paths.name.clone();
        let ours = move |p: &Path| {
            p.file_name().map(|n| n.to_os_string()) == file
                || (p.parent().and_then(Path::file_name).is_some_and(|d| d == ".folio")
                    && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&name)))
        };
        let handler = move |res: notify::Result<notify::Event>| {
            if res.is_ok_and(|e| e.paths.iter().any(|p| ours(p))) {
                FileHost::tell(&watchers);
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
        *slot = Some(w);
    }
}
