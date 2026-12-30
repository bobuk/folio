//! The window with the list of documents over the catalog: the optional part of
//! `folio_ui::Host`. The rows, their order and the search are [`Lister`]'s, the same as
//! `folio list` prints. A document opens in a window of its own: another `folio open`.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use folio_core::{Changes, Error, Op};
use folio_look::Saved;
use folio_ui::{DocumentGroup, DocumentRow, Host, Notify, Snapshot};

use crate::host::catalog::{self, Lister, Row};
use crate::host::{self, Home};
use crate::notifications::{Brought, Router};
use crate::window::Prefs;

pub use crate::notifications::Opener;

pub struct ListHost {
    home: Home,
    list: Mutex<Lister>,
    router: Router,
    clock: fn() -> i64,
    prefs: Prefs,
}

impl ListHost {
    /// The list of `home`, with the documents of the project `from` is in.
    pub fn new(home: &Home, from: Option<&Path>) -> ListHost {
        ListHost {
            home: home.clone(),
            list: Mutex::new(Lister::new(home, from)),
            router: Router::new(home, Arc::new(open_window), host::now),
            clock: host::now,
            prefs: Prefs::default(),
        }
    }

    pub fn with_prefs(mut self, prefs: Option<PathBuf>) -> ListHost {
        self.prefs = Prefs::new(prefs);
        self
    }

    /// Another way to open a document, and the time by another clock, for tests.
    pub fn with_opener(mut self, open: Opener, clock: fn() -> i64) -> ListHost {
        self.router = Router::new(&self.home, open, clock);
        self.clock = clock;
        self
    }
}

/// `folio open` in its own process: the document's window outlives the list.
pub fn open_window(path: &Path) -> io::Result<()> {
    start(&[OsStr::new("open"), path.as_os_str()])
}

/// Another folio with these arguments, which outlives this one.
pub fn start(args: &[impl AsRef<OsStr>]) -> io::Result<()> {
    let mut c = Command::new(std::env::current_exe()?);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = c.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn drawn(r: Row) -> DocumentRow {
    DocumentRow {
        changed: r.modified.map(catalog::local_time).unwrap_or_default(),
        path: r.path,
        title: r.title,
        done: r.done,
        waiting: r.waiting,
        listening: r.listening,
        missing: r.missing,
        problem: r.problem,
    }
}

impl Host for ListHost {
    fn snapshot(&self) -> Snapshot {
        Snapshot::default()
    }

    fn apply(&self, _: Op) -> Result<Changes, Error> {
        Err(Error::Refused {
            rule: "list",
            message: "the list has no document to change".into(),
        })
    }

    /// The window reads the list again each second; only CM's look comes by a word.
    fn watch(&self, notify: Notify) {
        self.prefs.watch(move || notify());
    }

    fn look(&self) -> Option<Saved> {
        self.prefs.look()
    }

    fn documents(&self, group: DocumentGroup, search: &str) -> Option<Result<Vec<DocumentRow>, String>> {
        let group = match group {
            DocumentGroup::Open => catalog::Group::Open,
            DocumentGroup::Recent => catalog::Group::Recent,
            DocumentGroup::Done => catalog::Group::Done,
        };
        let mut list = self.list.lock().unwrap_or_else(|p| p.into_inner());
        let rows = list.rows(group, search, (self.clock)());
        Some(
            rows.map(|r| r.into_iter().map(drawn).collect())
                .map_err(|e| e.to_string()),
        )
    }

    fn open_document(&self, path: &Path) -> Result<(), String> {
        host::read(path).map_err(|e| e.to_string())?;
        let brought = self.router.bring(path).map_err(|e| e.to_string())?;
        // Only macOS lets another program put a window in front.
        if brought == Brought::Open && !cfg!(target_os = "macos") {
            return Err("its window is open already".into());
        }
        Ok(())
    }

    fn forget_document(&self, path: &Path) -> Result<(), String> {
        catalog::forget(&self.home, path).map_err(|e| e.to_string())
    }
}
