//! What `wait` and `review` read, one poll at a time (SPEC §5). The caller gives the time and
//! prints; the reader keeps the cursor and writes the heartbeat. Polling and printing never
//! say that the agent saw an event.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use folio_core::InstructionState;

use super::{Event, EventKind, Me, Paths, Result, events, owner, picks, read, reconcile, status, store};

/// The file and the log, by length and time: they change when someone writes.
type Stamps = [Option<(u64, SystemTime)>; 2];

fn stamps(paths: &Paths) -> Stamps {
    [&paths.file, &paths.events()].map(|p| {
        let m = std::fs::metadata(p).ok()?;
        Some((m.len(), m.modified().ok()?))
    })
}

pub struct Reader {
    file: PathBuf,
    paths: Paths,
    /// `review`: one long run. Else `wait`: a run per call.
    stream: bool,
    started: bool,
    cursor: Option<u64>,
    last: Option<Stamps>,
    me: Me,
    /// The last run the person had called when this reader started.
    run: Option<String>,
}

impl Reader {
    /// `folio review`: what is unfinished once at the start (before the cursor too: the agent
    /// may have lost it), then every new event once.
    pub fn stream(file: &Path, resume: Option<u64>) -> Reader {
        Reader::new(file, resume, true)
    }

    /// `folio wait`: events after `since`, and the choices and open instructions before it that
    /// nobody works on.
    pub fn wait(file: &Path, since: Option<u64>) -> Reader {
        Reader::new(file, since, false)
    }

    fn new(file: &Path, cursor: Option<u64>, stream: bool) -> Reader {
        Reader {
            file: file.to_path_buf(),
            paths: Paths::of(file),
            stream,
            started: false,
            cursor,
            last: None,
            me: Me::default(),
            run: None,
        }
    }

    /// Reads for `me`: a run the person called, or an agent that came by itself.
    pub fn by(mut self, me: Me) -> Reader {
        self.me = me;
        self
    }

    /// The last event id it knows of; a later read goes on from it.
    pub fn cursor(&self) -> u64 {
        self.cursor.unwrap_or(0)
    }

    /// One look at `now`: the events to print, by id. [`super::HostError::Taken`] when the person
    /// called another agent: this reader is over and says nothing more about the document.
    pub fn poll(&mut self, now: i64) -> Result<Vec<Event>> {
        if !self.started {
            read(&self.file)?;
            let held = store::lock(&self.paths)?;
            self.run = owner::reads(&held, &self.paths, &self.me, now)?;
        } else {
            owner::still(&self.paths, self.run.as_ref())?;
        }
        let written = stamps(&self.paths);
        if self.last != Some(written) {
            reconcile(&self.file, now)?;
            self.last = Some(written);
        }
        let start = !std::mem::replace(&mut self.started, true);
        status::heartbeat(&self.paths, now, start && self.stream)?;
        // The log before the document: an event that comes between them is after the cursor.
        let log = events::read(&self.paths.events());
        let end = log.last().map_or(0, |e| e.id);
        let mut found = match self.cursor {
            None => self.first(&log)?,
            Some(c) => {
                let mut out = self.again(&log, c, start, now)?;
                out.extend(log.iter().filter(|e| e.id > c).cloned());
                out
            }
        };
        if found.iter().any(|e| e.activation.is_some()) {
            let doc = read(&self.file)?.doc;
            found.iter_mut().for_each(|e| e.refresh(&doc));
        }
        for e in &mut found {
            e.superseded = e.overtaken(&log);
        }
        self.cursor = Some(end.max(self.cursor()));
        Ok(found)
    }

    /// With no cursor: the pending questions, the open instructions and the unfinished choices,
    /// or `done`.
    fn first(&self, log: &[Event]) -> Result<Vec<Event>> {
        let doc = read(&self.file)?.doc;
        if doc.done() {
            let done = log.iter().rev().find(|e| e.event == EventKind::Done);
            return Ok(done.cloned().into_iter().collect());
        }
        let asked = |p: &events::Pending| {
            log.iter()
                .rev()
                .find(|e| e.message.as_ref() == Some(&p.message))
                .cloned()
        };
        let mut out: Vec<Event> = events::pending(&doc)
            .iter()
            .filter(|p| p.state != Some(InstructionState::Open))
            .filter_map(asked)
            .collect();
        out.extend(events::open_instructions(&doc, log));
        out.extend(picks::unfinished(&doc, log, &status::read(&self.paths)));
        out.sort_by_key(|e| e.id);
        Ok(out)
    }

    /// Choices and instructions up to `cursor` to say again: reading them did no work.
    fn again(&self, log: &[Event], cursor: u64, start: bool, now: i64) -> Result<Vec<Event>> {
        let stays = |e: &Event| e.decides() || e.activation.is_some();
        let any = log.iter().any(|e| stays(e) && e.id <= cursor);
        if !any || (self.stream && !start) {
            return Ok(Vec::new());
        }
        let doc = read(&self.file)?.doc;
        let s = status::read(&self.paths);
        let mut out = events::open_instructions(&doc, log);
        if self.stream {
            out.extend(picks::unfinished(&doc, log, &s));
        } else {
            let word = |e: &Event| e.message.as_ref().and_then(|m| s.last_word(m));
            out.retain(|e| word(e).is_none_or(|at| now - at >= status::FRESH));
            out.extend(picks::owed(&doc, log, &s, now));
        }
        out.retain(|e| e.id <= cursor);
        out.sort_by_key(|e| e.id);
        out.iter_mut().for_each(|e| e.again = true);
        Ok(out)
    }

    /// `e` is printed.
    pub fn delivered(&self, e: &Event) -> Result<()> {
        Ok(status::delivered(&self.paths, e.id)?)
    }

    /// The run ends in order. A called agent's reader says nothing here: folio watches for it.
    pub fn stop(&self, now: i64) -> Result<()> {
        if self.me.called() || owner::still(&self.paths, self.run.as_ref()).is_err() {
            return Ok(());
        }
        Ok(status::stopped(&self.paths, now)?)
    }
}
