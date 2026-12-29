//! What is kept for the tasks of a document (SPEC §9): `tasks.json` in the document's state, with
//! the person's edits, the chosen destination and the last send of each task. It is written whole
//! under the document's lock, on what the file holds now. A file this folio cannot read is never
//! written over: its sends would be forgotten, and made again.
//!
//! Who sends holds `tasks.lock` there to the end, and the one an older folio looks at too while its
//! files are in use: a send goes on when they move. A send that is written down while nobody holds
//! the lock was cut off: nobody knows what came of it until the destination says.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::PathBuf;

use folio_core::Document;
use folio_core::tasks::send::{SentState, VERSION};
use folio_core::tasks::{Record, document_key};
use serde::Deserialize;
use serde_json::Value;

use crate::host::store::{self, Fault, Lock, Paths};
use crate::host::{DocFile, HostError, Result, now};

#[derive(Clone)]
pub struct Journal {
    file: DocFile,
    fault: Option<Fault>,
}

/// The right to send: dropped, or with the process gone, somebody else may.
pub struct Sender(Vec<File>);

impl Sender {
    /// Only for tests: copies of the descriptors of its locks, as a child has them from its start
    /// until its program runs. They share the locks.
    pub fn copies(&self) -> io::Result<Vec<File>> {
        self.0.iter().map(File::try_clone).collect()
    }
}

impl Drop for Sender {
    /// Closing the files is not enough: a child that another thread starts now has copies of the
    /// descriptors until its program runs, and they would hold the locks.
    fn drop(&mut self) {
        for f in &self.0 {
            let _ = f.unlock();
        }
    }
}

impl Journal {
    pub fn of(file: &DocFile) -> Journal {
        Journal {
            file: file.clone(),
            fault: None,
        }
    }

    pub fn with_fault(mut self, fault: Fault) -> Journal {
        self.fault = Some(fault);
        self
    }

    /// What is kept; a new record, written nowhere, when there is none.
    pub fn read(&self, doc: &Document) -> Result<Record> {
        store::steady(&self.file, |paths| self.read_at(paths, doc))
    }

    fn read_at(&self, paths: &Paths, doc: &Document) -> Result<Record> {
        let path = paths.tasks();
        let unknown = |why: String| {
            HostError::Refused(format!(
                "{} is not a file this folio can read ({why}); it stays as it is, since it says which tasks are made",
                path.display()
            ))
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let name = self.file.file_name().unwrap_or_default();
                return Ok(Record::new(document_key(&name.to_string_lossy(), doc)));
            }
            Err(e) if e.kind() != io::ErrorKind::InvalidData => return Err(e.into()),
            Err(e) => return Err(unknown(e.to_string())),
        };
        let value: Value = serde_json::from_str(&text).map_err(|e| unknown(e.to_string()))?;
        let version = &value["folio_tasks"];
        if *version != VERSION {
            return Err(unknown(format!("its version is {version}")));
        }
        let record = Record::deserialize(&value).map_err(|e| unknown(e.to_string()))?;
        // The next write would lose what is not in the record.
        if serde_json::to_value(&record).ok() != Some(value) {
            return Err(unknown("it has parts this folio does not know".into()));
        }
        Ok(record)
    }

    /// Changes what is kept, under the document's lock. Nothing is written when `f` refuses.
    pub fn change<T>(&self, doc: &Document, f: impl FnOnce(&mut Record) -> Result<T>) -> Result<T> {
        self.change_held(doc, |_, r| f(r))
    }

    fn change_held<T>(&self, doc: &Document, f: impl FnOnce(&Lock, &mut Record) -> Result<T>) -> Result<T> {
        let held = store::lock(&self.file, now())?;
        let mut record = self.read_at(held.paths(), doc)?;
        let before = record.clone();
        let out = f(&held, &mut record)?;
        if record != before {
            let text = serde_json::to_string_pretty(&record).map_err(io::Error::other)?;
            let go_on = |s| self.fault.as_ref().map_or(Ok(()), |f| f(s));
            store::write_atomic_by(&held.paths().tasks(), &text, &go_on)?;
        }
        Ok(out)
    }

    /// The right to send; `None` while another window has it.
    pub fn sender(&self) -> Result<Option<Sender>> {
        // Under the document's lock, as every look at it: no look can be taken for a sender.
        let held = store::lock(&self.file, now())?;
        self.try_sender(&held)
    }

    /// The locks of who sends: folio's own one, and the one next to the document where an older
    /// folio may use it. What began there goes on after the files moved.
    fn locks(&self, held: &Lock) -> Vec<PathBuf> {
        let own = Paths::own(&self.file).sending();
        let old = Paths::adjacent(&self.file).sending();
        let too = held.paths().is_adjacent() || old.exists();
        [Some(own), too.then_some(old)].into_iter().flatten().collect()
    }

    fn try_sender(&self, held: &Lock) -> Result<Option<Sender>> {
        // From the first lock on: without the second one it is given back.
        let mut out = Sender(Vec::new());
        for path in self.locks(held) {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let f = OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
            match f.try_lock() {
                Ok(()) => out.0.push(f),
                Err(TryLockError::WouldBlock) => return Ok(None),
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
        Ok(Some(out))
    }

    /// Somebody sends right now.
    fn sending(&self, held: &Lock) -> Result<bool> {
        Ok(self.locks(held).iter().any(|p| p.exists()) && self.try_sender(held)?.is_none())
    }

    /// [`Journal::change`] of what the person decides: refused while the tasks are being sent, so
    /// what goes out is what they approved.
    pub fn decide<T>(&self, doc: &Document, f: impl FnOnce(&mut Record) -> Result<T>, busy: HostError) -> Result<T> {
        self.change_held(doc, |held, r| match self.sending(held)? {
            true => Err(busy),
            false => f(r),
        })
    }

    /// Whether a send that is written down is on its way now. Asks only when there is one.
    pub fn live(&self, record: &Record) -> Result<bool> {
        let open = |s: &folio_core::tasks::Sent| matches!(s.state, SentState::Sending { .. });
        if !record.sent.values().flat_map(|t| t.values()).any(open) {
            return Ok(false);
        }
        let held = store::lock(&self.file, now())?;
        self.sending(&held)
    }
}
