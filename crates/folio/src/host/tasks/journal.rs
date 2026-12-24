//! What is kept for the tasks of a document (SPEC §9): `.folio/<file>.tasks.json`, with the
//! person's edits, the chosen destination and the last send of each task. It is written whole
//! under the document's lock, on what the file holds now. A file this folio cannot read is never
//! written over: its sends would be forgotten, and made again.
//!
//! Who sends holds `.folio/<file>.tasks.lock` to the end. A send that is written down while
//! nobody holds it was cut off: nobody knows what came of it until the destination says.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

use folio_core::Document;
use folio_core::tasks::send::{SentState, VERSION};
use folio_core::tasks::{Record, document_key};
use serde::Deserialize;
use serde_json::Value;

use crate::host::store::{self, Fault, Paths};
use crate::host::{HostError, Result};

#[derive(Clone)]
pub struct Journal {
    paths: Paths,
    fault: Option<Fault>,
}

/// The right to send: dropped, or with the process gone, somebody else may.
pub struct Sender(#[allow(dead_code)] File);

impl Journal {
    pub fn of(file: &Path) -> Journal {
        Journal {
            paths: Paths::of(file),
            fault: None,
        }
    }

    pub fn with_fault(mut self, fault: Fault) -> Journal {
        self.fault = Some(fault);
        self
    }

    /// What is kept; a new record, written nowhere, when there is none.
    pub fn read(&self, doc: &Document) -> Result<Record> {
        let path = self.paths.tasks();
        let unknown = |why: String| {
            HostError::Refused(format!(
                "{} is not a file this folio can read ({why}); it stays as it is, since it says which tasks are made",
                path.display()
            ))
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let name = self.paths.file.file_name().unwrap_or_default();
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
        let _held = store::lock(&self.paths)?;
        let mut record = self.read(doc)?;
        let before = record.clone();
        let out = f(&mut record)?;
        if record != before {
            let text = serde_json::to_string_pretty(&record).map_err(io::Error::other)?;
            let go_on = |s| self.fault.as_ref().map_or(Ok(()), |f| f(s));
            store::write_atomic_by(&self.paths.tasks(), &text, &go_on)?;
        }
        Ok(out)
    }

    /// The right to send; `None` while another window has it.
    pub fn sender(&self) -> Result<Option<Sender>> {
        // Under the document's lock, as every look at it: no look can be taken for a sender.
        let _held = store::lock(&self.paths)?;
        self.try_sender()
    }

    fn try_sender(&self) -> Result<Option<Sender>> {
        std::fs::create_dir_all(&self.paths.dir)?;
        let f = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.paths.sending())?;
        match f.try_lock() {
            Ok(()) => Ok(Some(Sender(f))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e.into()),
        }
    }

    /// Somebody sends right now. The caller holds the document's lock.
    fn sending(&self) -> Result<bool> {
        Ok(self.paths.sending().exists() && self.try_sender()?.is_none())
    }

    /// [`Journal::change`] of what the person decides: refused while the tasks are being sent, so
    /// what goes out is what they approved.
    pub fn decide<T>(&self, doc: &Document, f: impl FnOnce(&mut Record) -> Result<T>, busy: HostError) -> Result<T> {
        self.change(doc, |r| match self.sending()? {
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
        let _held = store::lock(&self.paths)?;
        self.sending()
    }
}
