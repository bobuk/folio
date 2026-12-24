//! The tasks of a finished document on the disk (SPEC §9): the preview of what is kept, the
//! person's edits, a look at the destination, and the creation.
//!
//! [`Desk::create`] is the only way out, and it takes an [`Approval`]: the window makes one from
//! a click on the very words it shows. No command, file or variable leads to it. Each send is
//! written down before it starts and after it ended ([`journal`]). A send nobody saw the end of
//! is never repeated until the destination says that the task is not there.

pub mod cm;
#[cfg(feature = "window")]
pub mod desk;
pub mod github;
pub mod journal;
pub mod markdown;
pub mod programs;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use folio_core::Document;
use folio_core::tasks::preview::words_of;
use folio_core::tasks::send::SentState;
use folio_core::tasks::{
    Approval, Destination, Edit, EditError, Made, Payload, Preview, Record, Refusal, Relations, Report, Sent, Task,
    TaskId, Unavailable,
};

use self::journal::Journal;
use self::programs::{Broken, Commands, Installed};
use super::binding::Env;
use super::store::Fault;
use super::{HostError, POLICY, Result, files_root, now, read, writable};

/// How long a send that was cut off may still arrive, in seconds: before that a destination
/// without the task proves nothing.
pub const SETTLE: i64 = 60;

/// One thing at a destination that may be a task.
pub struct Entry {
    /// Its words, where the mark is.
    pub text: String,
    pub made: Made,
}

/// What a look at a destination found.
pub struct Seen {
    pub entries: Vec<Entry>,
    /// Nothing that was sent can be missing here.
    pub complete: bool,
}

/// Why a send gave no task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendError {
    /// Nothing was sent.
    Never(String),
    /// The command ended with an error; it may have made the task before that.
    Ended(String),
    /// Nobody saw how it ended.
    Unclear(String),
}

impl From<Broken> for SendError {
    fn from(b: Broken) -> SendError {
        match b {
            Broken::Missing => SendError::Never("the command did not start".into()),
            Broken::Cut(why) => SendError::Unclear(why),
        }
    }
}

/// What the person did not get, in the host's words.
fn kept(e: HostError) -> Refusal {
    Refusal::Kept(e.to_string())
}

/// The document, done and with no errors; else why it has no tasks.
pub fn finished(file: &Path) -> Result<Document> {
    let doc = writable(file, read(file)?)?.doc;
    if doc.done() {
        return Ok(doc);
    }
    let readiness = Box::new(doc.readiness(&POLICY));
    let why = match readiness.ready() {
        true => "nothing holds it, the person presses Done in its window".to_owned(),
        false => readiness.describe(),
    };
    Err(HostError::Unfinished { readiness, why })
}

/// The tasks of one document.
#[derive(Clone)]
pub struct Desk {
    file: PathBuf,
    journal: Journal,
    commands: Arc<dyn Commands>,
    clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    /// The folders whose files are known by a relative path in what goes out.
    roots: Vec<String>,
}

impl Desk {
    pub fn new(file: &Path, commands: Arc<dyn Commands>) -> Desk {
        let file = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
        let own = file.parent().map(Path::to_path_buf);
        let mut roots = Vec::new();
        for dir in [files_root(&file), own].into_iter().flatten() {
            let real = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
            for d in [dir, real] {
                let d = d.display().to_string();
                if !roots.contains(&d) {
                    roots.push(d);
                }
            }
        }
        Desk {
            journal: Journal::of(&file),
            file,
            commands,
            clock: Arc::new(now),
            roots,
        }
    }

    /// With the `cm` and `gh` of this computer. Nothing starts before the person chooses one.
    pub fn installed(file: &Path, env: &Env) -> Desk {
        Desk::new(file, Arc::new(Installed::from_env(env)))
    }

    /// With a test's own time.
    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Desk {
        self.clock = Arc::new(clock);
        self
    }

    /// With writes of the record that a test ends.
    pub fn with_fault(mut self, fault: Fault) -> Desk {
        self.journal = self.journal.with_fault(fault);
        self
    }

    /// What the window shows and `folio tasks --json` prints. It writes nothing and starts
    /// nothing.
    pub fn preview(&self) -> Result<Preview> {
        let doc = finished(&self.file)?;
        let record = self.journal.read(&doc)?;
        let live = self.journal.live(&record)?;
        Ok(Preview::of(&doc, &record, &self.roots, live))
    }

    /// Keeps one change of the person.
    pub fn edit(&self, edit: &Edit) -> std::result::Result<(), EditError> {
        let doc = finished(&self.file).map_err(|e| EditError::Kept(e.to_string()))?;
        let mut refused = None;
        let out = self.decide(&doc, |r| {
            match r.edits.with(&doc, edit, |t| r.may_exist(t)) {
                Ok(edits) => r.edits = edits,
                Err(e) => refused = Some(e),
            }
            Ok(())
        });
        match (refused, out) {
            (Some(e), _) => Err(e),
            (None, out) => out,
        }
    }

    fn decide(&self, doc: &Document, f: impl FnOnce(&mut Record) -> Result<()>) -> std::result::Result<(), EditError> {
        let busy = HostError::Taken(String::new());
        self.journal.decide(doc, f, busy).map_err(|e| match e {
            HostError::Taken(_) => EditError::Sending,
            e => EditError::Kept(e.to_string()),
        })
    }

    /// Takes `to` as the destination; [`Desk::check`] looks at it.
    pub fn choose(&self, to: &Destination) -> std::result::Result<(), EditError> {
        let doc = finished(&self.file).map_err(|e| EditError::Kept(e.to_string()))?;
        let to = match to {
            Destination::Cm { project } => Destination::Cm {
                project: project.trim().to_owned(),
            },
            Destination::GitHub { repository } => Destination::GitHub {
                repository: github::name_of(repository),
            },
            Destination::Markdown { file } => Destination::Markdown {
                file: markdown::name_of(&self.file, file),
            },
        };
        self.decide(&doc, |r| {
            r.report = None;
            r.destination = Some(to);
            Ok(())
        })
    }

    fn probe(&self, to: &Destination) -> Report {
        let commands = self.commands.as_ref();
        match to {
            Destination::Cm { project } => cm::probe(commands, project),
            Destination::GitHub { repository } => github::probe(commands, repository),
            Destination::Markdown { file } => markdown::probe(&self.file, file),
        }
    }

    /// Looks at the chosen destination: whether it takes tasks, and how it takes their edges. It
    /// only reads there.
    pub fn check(&self) -> Result<()> {
        let doc = finished(&self.file)?;
        let Some(to) = self.journal.read(&doc)?.destination else {
            return Ok(());
        };
        let report = self.probe(&to);
        self.journal.change(&doc, |r| {
            // The person may have chosen another one meanwhile.
            if r.destination.as_ref() == Some(&to) {
                r.report = Some(report);
            }
            Ok(())
        })
    }

    /// Creates what the person approved, each task after those before it. What is there already
    /// is not sent again. What came of each one is in the preview.
    pub fn create(&self, approval: &Approval) -> std::result::Result<(), Refusal> {
        let Some(_sender) = self.journal.sender().map_err(kept)? else {
            return Err(Refusal::Busy);
        };
        let doc = finished(&self.file).map_err(kept)?;
        let to = approval.destination.clone();
        if self.journal.read(&doc).map_err(kept)?.destination.as_ref() != Some(&to) {
            return Err(Refusal::Changed);
        }
        // Again now: a repository may have become public since the person looked.
        let report = self.probe(&to);
        let record = self
            .journal
            .change(&doc, |r| {
                r.report = Some(report.clone());
                Ok(r.clone())
            })
            .map_err(kept)?;
        if let Some(why) = report.unavailable.clone() {
            return Err(Refusal::Unavailable(why));
        }
        let preview = Preview::of(&doc, &record, &self.roots, false);
        if preview.words != approval.words {
            return Err(Refusal::Changed);
        }
        if !preview.problems.is_empty() {
            return Err(Refusal::Problems);
        }
        if preview.outgoing.is_empty() {
            return Err(Refusal::Nothing);
        }
        if report.exposed() && !approval.publish {
            return Err(Refusal::Unconfirmed);
        }
        let round = Round {
            desk: self,
            doc: &doc,
            record: &record,
            preview: &preview,
            to: &to,
            native: report.relations == Relations::Native,
        };
        round.run()
    }

    /// The file an entry is in, for a link that is no address.
    pub fn place(&self, link: &str) -> PathBuf {
        markdown::at(&self.file, link)
    }
}

/// One creation, with everything the person approved.
struct Round<'a> {
    desk: &'a Desk,
    doc: &'a Document,
    record: &'a Record,
    preview: &'a Preview,
    to: &'a Destination,
    native: bool,
}

impl Round<'_> {
    fn seen(&self, since: i64) -> std::result::Result<Seen, String> {
        let commands = self.desk.commands.as_ref();
        match self.to {
            Destination::Cm { project } => cm::seen(commands, project),
            Destination::GitHub { repository } => github::seen(commands, repository, since),
            Destination::Markdown { file } => markdown::seen(&self.desk.file, file),
        }
    }

    fn send(&self, p: &Payload, after: &[String]) -> std::result::Result<Made, SendError> {
        let commands = self.desk.commands.as_ref();
        match self.to {
            Destination::Cm { project } => cm::send(commands, project, p, after),
            Destination::GitHub { repository } => github::send(commands, repository, p, after),
            Destination::Markdown { file } => {
                let title = self.preview.title.as_deref();
                markdown::send(&self.desk.file, file, &self.record.document, title, p)
            }
        }
    }

    /// The task, or one merged into it, at the destination.
    fn known(&self, task: &Task, seen: &Seen) -> Option<Made> {
        let mark = |e: &&Entry| task.covers().any(|id| e.text.contains(&self.record.token(id)));
        Some(seen.entries.iter().find(mark)?.made.clone())
    }

    fn keep(&self, task: &Task, p: &Payload, state: SentState, at: i64) -> Result<()> {
        let sent = Sent {
            state,
            at,
            title: p.title.clone(),
            merged: task.merged.clone(),
            words: words_of(p),
        };
        self.desk.journal.change(self.doc, |r| {
            let there = r.sent.entry(self.to.key()).or_default();
            // A record under a merged task goes on under this one.
            there.retain(|id, s| !task.covers().any(|c| c == id || s.merged.contains(c)));
            there.insert(task.id.clone(), sent);
            Ok(())
        })
    }

    fn run(&self) -> std::result::Result<(), Refusal> {
        let mut made: BTreeMap<TaskId, String> = BTreeMap::new();
        let before = |t: &Task| self.record.sent_to(self.to, t).map(|(_, s)| s);
        for v in &self.preview.tasks {
            if let Some(SentState::Created(m)) = before(&v.task).map(|s| &s.state) {
                made.insert(v.task.id.clone(), m.id.clone());
            }
        }
        // The destination first: it knows of sends whose end nobody saw, and of those of a
        // record that was lost. With no answer from it nothing is sent.
        let open = |t: &&Payload| self.preview.task(&t.task).and_then(|v| before(&v.task)).map(|s| s.at);
        let now = || (self.desk.clock)();
        let since = self.preview.outgoing.iter().filter_map(|p| open(&p)).min();
        let seen = self.seen(since.unwrap_or_else(now));
        let seen = seen.map_err(|why| Refusal::Unavailable(Unavailable::Failed(why)))?;
        for p in &self.preview.outgoing {
            let Some(task) = self.preview.task(&p.task).map(|v| &v.task) else {
                continue;
            };
            if let Some(m) = self.known(task, &seen) {
                made.insert(task.id.clone(), m.id.clone());
                self.keep(task, p, SentState::Created(m), now()).map_err(kept)?;
                continue;
            }
            if let Some(Sent {
                state: SentState::Sending { .. },
                at,
                ..
            }) = before(task)
            {
                // A file has no send on its way.
                let file = matches!(self.to, Destination::Markdown { .. });
                let why = match seen.complete {
                    false => Some("the destination has too many entries to be sure"),
                    true if !file && now() - at < SETTLE => Some("it may still arrive; try again in a minute"),
                    true => None,
                };
                if let Some(why) = why {
                    let error = Some(why.to_owned());
                    self.keep(task, p, SentState::Sending { error }, *at).map_err(kept)?;
                    continue;
                }
            }
            let after: Option<Vec<String>> = task.depends_on.iter().map(|d| made.get(d).cloned()).collect();
            // A task before it is not there: it waits.
            let Some(after) = after else { continue };
            let at = now();
            self.keep(task, p, SentState::Sending { error: None }, at)
                .map_err(kept)?;
            let state = match self.send(p, if self.native { &after } else { &[] }) {
                Ok(m) => SentState::Created(m),
                Err(SendError::Never(error)) => SentState::Failed { error },
                Err(SendError::Ended(error)) => self.look(task, at, error, true),
                Err(SendError::Unclear(error)) => self.look(task, at, error, false),
            };
            if let SentState::Created(m) = &state {
                made.insert(task.id.clone(), m.id.clone());
            }
            self.keep(task, p, state, at).map_err(kept)?;
        }
        Ok(())
    }

    /// What came of a send with no answer: the destination says. `ended`: the command came to its
    /// end, so what is not there now will not come.
    fn look(&self, task: &Task, at: i64, error: String, ended: bool) -> SentState {
        match self.seen(at) {
            Ok(s) => match self.known(task, &s) {
                Some(m) => SentState::Created(m),
                None if ended && s.complete => SentState::Failed { error },
                None => SentState::Sending { error: Some(error) },
            },
            Err(_) => SentState::Sending { error: Some(error) },
        }
    }
}
