//! [`Desk`] as the window's: what asks a command goes to a thread, so the window never waits for
//! a network, and what is being sent goes on to its end when the window closes.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use folio_core::tasks::{Approval, Destination, Edit, EditError, Preview, Refusal};
use folio_ui::{Notify, TaskDesk, TaskWork};

use super::{Desk, kept};

#[derive(Default)]
struct Now {
    work: Option<TaskWork>,
    /// Another destination was chosen while one was looked at.
    again: bool,
    refused: Option<Refusal>,
    threads: Vec<JoinHandle<()>>,
    watchers: Vec<Notify>,
}

/// The tasks of one document for its window. Clones are the same one.
#[derive(Clone)]
pub struct WindowDesk {
    desk: Desk,
    now: Arc<Mutex<Now>>,
}

impl WindowDesk {
    pub fn new(desk: Desk) -> WindowDesk {
        WindowDesk {
            desk,
            now: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn tell(&self) {
        let all = self.lock().watchers.clone();
        all.iter().for_each(|w| w());
    }

    /// Waits until everything that was started has ended.
    pub fn finish(&self) {
        loop {
            let threads = std::mem::take(&mut self.lock().threads);
            if threads.is_empty() {
                return;
            }
            for t in threads {
                let _ = t.join();
            }
        }
    }

    /// Runs `f` apart; `what` shows meanwhile. A destination chosen before the end is looked at
    /// then.
    fn start(&self, what: TaskWork, f: impl FnOnce(&WindowDesk) + Send + 'static) {
        let mine = self.clone();
        let mut now = self.lock();
        now.work = Some(what);
        now.threads.push(std::thread::spawn(move || {
            f(&mine);
            while !mine.over() {
                mine.check();
            }
            mine.tell();
        }));
    }

    /// Ends the work, when nothing else was asked for meanwhile.
    fn over(&self) -> bool {
        let mut now = self.lock();
        if std::mem::take(&mut now.again) {
            return false;
        }
        now.work = None;
        true
    }

    fn check(&self) {
        if let Err(e) = self.desk.check() {
            self.lock().refused = Some(kept(e));
        }
    }
}

impl TaskDesk for WindowDesk {
    fn preview(&self) -> Result<Preview, String> {
        self.desk.preview().map_err(|e| e.to_string())
    }

    fn watch(&self, notify: Notify) {
        self.lock().watchers.push(notify);
    }

    fn work(&self) -> Option<TaskWork> {
        self.lock().work
    }

    fn refused(&self) -> Option<Refusal> {
        self.lock().refused.clone()
    }

    fn edit(&self, edit: &Edit) -> Result<(), EditError> {
        self.lock().refused = None;
        self.desk.edit(edit)
    }

    fn choose(&self, to: &Destination) -> Result<(), EditError> {
        self.desk.choose(to)?;
        {
            let mut now = self.lock();
            now.refused = None;
            if now.work.is_some() {
                now.again = true;
                return Ok(());
            }
        }
        self.start(TaskWork::Checking, WindowDesk::check);
        Ok(())
    }

    fn create(&self, approval: &Approval) {
        {
            let mut now = self.lock();
            if now.work.is_some() {
                now.refused = Some(Refusal::Busy);
                return;
            }
            now.refused = None;
        }
        let approval = approval.clone();
        self.start(TaskWork::Sending, move |s| {
            let out = s.desk.create(&approval);
            s.lock().refused = out.err();
        });
    }

    fn place(&self, link: &str) -> Option<PathBuf> {
        Some(self.desk.place(link))
    }
}
