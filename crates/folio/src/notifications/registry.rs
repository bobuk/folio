//! What the open windows of folio tell each other, in `notifications/` of folio's own folder. Each
//! window is a process of its own, so:
//!
//! - `windows/<name>.json` says which document a window has and what waits there. The window holds
//!   `<name>.lock` while it is open; with nobody holding it the window is gone, also when it was
//!   killed, and counts no more.
//! - `posted/<id>.json` says what a notification stands for, so the system gets no path.
//! - `pressed/<id>.json` is a posted one that was pressed, until a window of its document takes it.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use folio_ui::Waits;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::Press;
use crate::host::Home;
use crate::host::store::{lock_file, own_folder, write_atomic};

/// A press nobody took within a minute is over: the window did not open.
const PRESSED: i64 = 60;
/// How long a posted notification is known, in seconds: two weeks.
const POSTED: i64 = 14 * 24 * 60 * 60;

/// An open window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    pub document: PathBuf,
    pub decisions: BTreeSet<String>,
    pub threads: BTreeSet<String>,
}

/// What a notification stands for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posted {
    pub document: PathBuf,
    /// The window that posted it: when it is still open, the press is its own.
    pub window: String,
    pub targets: Vec<String>,
    /// When it was posted, then when it was pressed.
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Registry {
    dir: PathBuf,
}

/// The place of one open window; it goes with the value.
pub struct Slot {
    dir: PathBuf,
    name: String,
    _lock: File,
}

/// A short name of a document that tells nothing about it.
pub fn name_of(document: &Path) -> String {
    let hash = Sha256::digest(document.as_os_str().as_encoded_bytes());
    hash.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// A name folio gave: it leads to no other folder.
fn ours(name: &str) -> bool {
    !name.is_empty() && name.len() < 100 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// The names of the files in `dir` with this extension, in order.
fn names(dir: &Path, extension: &str) -> Vec<String> {
    let all = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut out: Vec<String> = all
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == extension))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_owned()))
        .filter(|n| ours(n))
        .collect();
    out.sort();
    out
}

impl Registry {
    pub fn of(home: &Home) -> Registry {
        Registry {
            dir: home.state().join("notifications"),
        }
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// A window comes and goes, and the gone ones are found, one folio at a time.
    fn alone(&self) -> io::Result<File> {
        own_folder(&self.folder("windows"))?;
        lock_file(&self.dir.join("lock"))
    }

    /// A window over `document` opens in this process.
    pub fn enter(&self, document: &Path) -> io::Result<Slot> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let _alone = self.alone()?;
        let name = format!("w{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
        let dir = self.folder("windows");
        let lock = File::create(dir.join(format!("{name}.lock")))?;
        lock.lock()?;
        let slot = Slot { dir, name, _lock: lock };
        slot.write(document, &Waits::default())?;
        Ok(slot)
    }

    /// The windows that are open now, by name. What a killed one left behind goes.
    pub fn windows(&self) -> Vec<(String, Open)> {
        let dir = self.folder("windows");
        if !dir.is_dir() {
            return Vec::new();
        }
        let Ok(_alone) = self.alone() else {
            return Vec::new();
        };
        let lives = |name: &String| {
            let lock = dir.join(format!("{name}.lock"));
            let free = File::open(&lock).is_ok_and(|f| f.try_lock().is_ok());
            if free {
                let _ = fs::remove_file(dir.join(format!("{name}.json")));
                let _ = fs::remove_file(lock);
            }
            !free
        };
        let all = names(&dir, "lock").into_iter().filter(lives);
        all.filter_map(|name| {
            let w = read(&dir.join(format!("{name}.json")))?;
            Some((name, w))
        })
        .collect()
    }

    pub fn post(&self, id: &str, posted: &Posted) -> io::Result<()> {
        let dir = self.folder("posted");
        own_folder(&dir)?;
        for old in names(&dir, "json") {
            let path = dir.join(format!("{old}.json"));
            if read::<Posted>(&path).is_none_or(|p| posted.at - p.at > POSTED) {
                let _ = fs::remove_file(path);
            }
        }
        write_atomic(&dir.join(format!("{id}.json")), serde_json::to_string(posted)?)
    }

    /// The notification was pressed: a window of its document may take it. `None`: folio posted no
    /// such one, or it was pressed before.
    pub fn press(&self, press: &Press, now: i64) -> Option<Posted> {
        if !ours(&press.id) {
            return None;
        }
        let file = format!("{}.json", press.id);
        let from = self.folder("posted").join(&file);
        let mut p: Posted = read(&from)?;
        (p.at, p.token) = (now, press.token.clone());
        fs::remove_file(from).ok()?;
        let dir = self.folder("pressed");
        own_folder(&dir).ok()?;
        write_atomic(&dir.join(file), serde_json::to_string(&p).ok()?).ok()?;
        Some(p)
    }

    /// The presses for `document` that `window` may take: those of its own notifications, and those
    /// of a window that is gone.
    fn presses(&self, document: &Path, window: &str, now: i64) -> Vec<(PathBuf, Posted)> {
        let dir = self.folder("pressed");
        let mut out = Vec::new();
        let mut open: Option<Vec<String>> = None;
        for name in names(&dir, "json") {
            let path = dir.join(format!("{name}.json"));
            let Some(p) = read::<Posted>(&path).filter(|p| now - p.at <= PRESSED) else {
                let _ = fs::remove_file(path);
                continue;
            };
            if p.document != document {
                continue;
            }
            let open = open.get_or_insert_with(|| self.windows().into_iter().map(|(n, _)| n).collect());
            if p.window == window || !open.contains(&p.window) {
                out.push((path, p));
            }
        }
        out
    }

    pub fn waits_for(&self, document: &Path, window: &str, now: i64) -> bool {
        !self.presses(document, window, now).is_empty()
    }

    /// Takes the last press for this window; the others for it are over with it.
    pub fn take(&self, document: &Path, window: &str, now: i64) -> Option<Posted> {
        let all = self.presses(document, window, now);
        // Who removes the file has it: two windows of one document do not both come.
        let mine = all.into_iter().filter(|(path, _)| fs::remove_file(path).is_ok());
        mine.map(|(_, p)| p).max_by_key(|p| p.at)
    }
}

/// How many different things wait in `windows` and in `mine`, this window, which counts also when
/// folio could not write its file. The same document in two of them counts once.
pub fn count<'a>(windows: impl IntoIterator<Item = &'a Open>, mine: Option<(&'a Path, &'a Waits)>) -> usize {
    let mut all: BTreeSet<(&Path, bool, &str)> = BTreeSet::new();
    for w in windows {
        all.extend(w.decisions.iter().map(|d| (&*w.document, true, d.as_str())));
        all.extend(w.threads.iter().map(|t| (&*w.document, false, t.as_str())));
    }
    if let Some((document, w)) = mine {
        all.extend(w.decisions.iter().map(|d| (document, true, d.as_str())));
        all.extend(w.threads.iter().map(|t| (document, false, t.as_str())));
    }
    all.len()
}

impl Slot {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn write(&self, document: &Path, waits: &Waits) -> io::Result<()> {
        let open = Open {
            document: document.to_path_buf(),
            decisions: waits.decisions.clone(),
            threads: waits.threads.iter().map(ToString::to_string).collect(),
        };
        let path = self.dir.join(format!("{}.json", self.name));
        write_atomic(&path, serde_json::to_string(&open)?)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.dir.join(format!("{}.json", self.name)));
        let _ = fs::remove_file(self.dir.join(format!("{}.lock", self.name)));
    }
}
