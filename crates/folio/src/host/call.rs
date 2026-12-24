//! The person calls the agent of a document (SPEC §5.1): what can be started now, their consent,
//! and the start itself, decided under the document's lock.
//!
//! A run is a process of its own (`folio agent serve`, [`super::runner`]), so it outlives the
//! window. For as long as it lives it holds `run.lock`: no process id is trusted, and a run
//! whose lock is free is over, however it ended.

use std::fs::File;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use folio_ui::{Action, Call, CallError, Calling, Failure, Offer, Run, Terms, Unfit, status::line};
use serde::{Deserialize, Serialize};

use super::binding::{self, Access, Binding, Conditions, Consent, Env, Home, Kind, Place, Record, VERSION};
use super::store::{self, Lock, Paths};
use super::{HostError, Result, owner, read};

/// How far a run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Starting,
    Working,
    Watching,
    Stopping,
    Finished,
    Stopped,
    Failed,
}

impl Phase {
    /// The run's process still has work or watches.
    pub fn lives(self) -> bool {
        !matches!(self, Phase::Finished | Phase::Stopped | Phase::Failed)
    }
}

/// [`Failure`] as the record has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Program,
    Login,
    Quota,
    Conversation,
    Limits,
    Changed,
    Unanswered,
    Lost,
    Other,
}

impl From<Failure> for Reason {
    fn from(f: Failure) -> Reason {
        match f {
            Failure::Program => Reason::Program,
            Failure::Login => Reason::Login,
            Failure::Quota => Reason::Quota,
            Failure::Conversation => Reason::Conversation,
            Failure::Limits => Reason::Limits,
            Failure::Changed => Reason::Changed,
            Failure::Unanswered => Reason::Unanswered,
            Failure::Lost => Reason::Lost,
            Failure::Other(_) => Reason::Other,
        }
    }
}

/// The last run of a document. It says nothing the agent said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunRecord {
    pub folio_run: u32,
    pub document: String,
    pub id: String,
    pub phase: Phase,
    /// The person wanted a new conversation, and it has not begun yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new_conversation: bool,
    pub since: i64,
    pub at: i64,
    /// How often the agent was started in this run.
    pub starts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Reason>,
    /// The exit code of the program, when it failed for no known reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<i32>,
}

impl Record for RunRecord {
    fn version(&self) -> u32 {
        self.folio_run
    }
    fn document(&self) -> &str {
        &self.document
    }
}

impl RunRecord {
    fn failure(&self) -> Option<Failure> {
        Some(match self.failure? {
            Reason::Program => Failure::Program,
            Reason::Login => Failure::Login,
            Reason::Quota => Failure::Quota,
            Reason::Conversation => Failure::Conversation,
            Reason::Limits => Failure::Limits,
            Reason::Changed => Failure::Changed,
            Reason::Unanswered => Failure::Unanswered,
            Reason::Lost => Failure::Lost,
            Reason::Other => Failure::Other(self.code),
        })
    }
}

/// The run to stop.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopRecord {
    pub folio_stop: u32,
    pub document: String,
    pub run: String,
}

impl Record for StopRecord {
    fn version(&self) -> u32 {
        self.folio_stop
    }
    fn document(&self) -> &str {
        &self.document
    }
}

/// One line of the log: when a run changed, and why it ended.
#[derive(Serialize)]
struct Logged<'a> {
    at: i64,
    run: &'a str,
    phase: Phase,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure: Option<Reason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<i32>,
}

/// Starts the process that keeps run `id` of the document. It gets the held `run.lock` and holds
/// it until it ends.
pub type Spawn = Arc<dyn Fn(&Path, &str, File) -> io::Result<()> + Send + Sync>;

/// Everything a call needs from around it; tests give their own.
#[derive(Clone)]
pub struct Calls {
    pub home: Home,
    pub env: Env,
    /// folio's own program: it keeps the run, and the agent answers with it.
    pub folio: PathBuf,
    clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    spawn: Spawn,
}

impl Calls {
    pub fn new(home: Home, env: Env, folio: PathBuf) -> Calls {
        let (program, vars) = (folio.clone(), env.clone());
        Calls {
            home,
            env,
            folio,
            clock: Arc::new(super::now),
            spawn: Arc::new(move |file, id, lock| serve(&program, &vars, file, id, lock)),
        }
    }

    /// For this process and its user; `None` with no home to keep consent in.
    pub fn from_env() -> Option<Calls> {
        let env: Env = std::env::vars_os().collect();
        Some(Calls::new(Home::of(&env)?, env, std::env::current_exe().ok()?))
    }

    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Calls {
        self.clock = Arc::new(clock);
        self
    }

    pub fn with_spawn(mut self, spawn: Spawn) -> Calls {
        self.spawn = spawn;
        self
    }

    /// What the window shows about calling the agent of `file`. A run that died without a word is
    /// ended here, so the person may call again at once; else it writes nothing.
    pub fn calling(&self, file: &Path) -> Calling {
        let Ok(place) = self.home.place(file) else {
            return Calling {
                offer: Offer::Unknown,
                run: None,
                failure: None,
            };
        };
        let mut last: Option<RunRecord> = place.read(&place.run()).ok().flatten();
        if last.as_ref().is_some_and(|r| r.phase.lives()) && !place.held(&place.run_lock()) {
            let paths = Paths::of(file);
            if let Ok(held) = store::lock(&paths) {
                let _ = self.bury(&held, &paths, &place);
            }
            last = place.read(&place.run()).ok().flatten();
        }
        let offer = match self.terms(&place, last.as_ref()) {
            Ok(Some(k)) => Offer::Ready {
                terms: k.terms,
                agreed: k.agreed,
                conversation: k.conversation,
            },
            Ok(None) => Offer::Unknown,
            Err(why) => Offer::Unfit(why),
        };
        let run = last.as_ref().and_then(|r| match r.phase {
            Phase::Starting => Some(Run::Starting),
            Phase::Working => Some(Run::Working),
            Phase::Watching => Some(Run::Watching),
            Phase::Stopping => Some(Run::Stopping),
            _ => None,
        });
        Calling {
            offer,
            failure: last.filter(|_| run.is_none()).and_then(|r| r.failure()),
            run,
        }
    }

    fn terms(&self, place: &Place, last: Option<&RunRecord>) -> std::result::Result<Option<Known>, Unfit> {
        let Some(b) = place.read::<Binding>(&place.binding()).map_err(unfit)? else {
            return Ok(None);
        };
        let c = binding::conditions(&b, &self.home, &self.env).map_err(unfit)?;
        // A damaged consent is none: the person is asked again.
        let consent: Option<Consent> = place.read(&place.consent()).ok().flatten();
        let lost = last.is_some_and(|r| r.failure == Some(Reason::Conversation) && r.since >= b.bound_at);
        Ok(Some(Known {
            agreed: consent.is_some_and(|a| a.conditions == c.mark),
            conversation: b.conversation.is_some() && !lost,
            terms: terms(&b, c),
            binding: b,
        }))
    }

    /// Starts the agent of `file`, when the person allowed these very conditions, nobody answers
    /// the document and the agent it had is silent or gone. All of it is decided under the
    /// document's lock: of two windows one starts it.
    pub fn call(&self, file: &Path, call: &Call) -> std::result::Result<(), CallError> {
        let other = |e: HostError| CallError::Other(e.to_string());
        let place = self.home.place(file).map_err(other)?;
        let paths = Paths::of(file);
        let held = store::lock(&paths).map_err(|e| other(e.into()))?;
        let doc = read(file).map_err(other)?.doc;
        self.bury(&held, &paths, &place).map_err(other)?;
        if doc.done() || place.held(&place.run_lock()) {
            return Err(CallError::Answering);
        }
        let now = (self.clock)();
        // As the window does, but with no two minutes for an agent that has yet to come.
        let agent = crate::window::agent_status(&paths, &doc);
        if !line(&doc, &agent, 0, now).is_some_and(|l| l.needs_person()) {
            return Err(CallError::Answering);
        }
        let last: Option<RunRecord> = place.read(&place.run()).ok().flatten();
        let known = self.terms(&place, last.as_ref()).map_err(CallError::Unfit)?;
        let Some(known) = known else {
            return Err(CallError::Changed);
        };
        let allowed = known.agreed || call.agrees;
        if known.terms.mark != call.terms.mark || !allowed || call.new_conversation == known.conversation {
            return Err(CallError::Changed);
        }
        let failed = |e: io::Error| CallError::Other(e.to_string());
        if !known.agreed {
            let consent = Consent {
                folio_consent: VERSION,
                document: place.document.clone(),
                program: known.binding.program.clone(),
                directory: known.binding.directory.clone(),
                access: known.binding.access,
                conditions: known.terms.mark.clone(),
                at: now,
            };
            place.write(&place.consent(), &consent).map_err(failed)?;
        }
        let lock = place.open(&place.run_lock()).map_err(failed)?;
        lock.lock().map_err(failed)?;
        let record = RunRecord {
            folio_run: VERSION,
            document: place.document.clone(),
            id: new_id(now),
            phase: Phase::Starting,
            new_conversation: call.new_conversation,
            since: now,
            at: now,
            starts: 0,
            failure: None,
            code: None,
        };
        write(&place, &record).map_err(failed)?;
        owner::take(&held, &paths, &record.id, now).map_err(failed)?;
        (self.spawn)(&paths.file, &record.id, lock).map_err(|_| {
            let _ = end(
                &held,
                &paths,
                &place,
                &record,
                Phase::Failed,
                Some(Failure::Other(None)),
                now,
            );
            CallError::Failed(Failure::Other(None))
        })
    }

    /// Asks the live run of `file` to end. Nothing else is touched.
    pub fn stop(&self, file: &Path) -> Result<()> {
        let place = self.home.place(file)?;
        let run: Option<RunRecord> = place.read(&place.run()).ok().flatten();
        let Some(run) = run.filter(|r| r.phase.lives() && place.held(&place.run_lock())) else {
            return Ok(());
        };
        let stop = StopRecord {
            folio_stop: VERSION,
            document: place.document.clone(),
            run: run.id,
        };
        Ok(place.write(&place.stop(), &stop)?)
    }

    /// The agent of the document with the rules it must be started with, when the person allowed
    /// these very conditions and they are still true. Asked before every start of the program.
    pub(super) fn allowed(&self, place: &Place) -> std::result::Result<(Binding, Vec<String>), Failure> {
        let b: Option<Binding> = place.read(&place.binding()).map_err(|_| Failure::Limits)?;
        let b = b.ok_or(Failure::Changed)?;
        let c = binding::conditions(&b, &self.home, &self.env).map_err(|e| match e {
            binding::Unfit::Program(_) => Failure::Program,
            binding::Unfit::Directory(_) => Failure::Changed,
            _ => Failure::Limits,
        })?;
        let consent: Option<Consent> = place.read(&place.consent()).ok().flatten();
        match consent {
            Some(a) if a.conditions == c.mark => Ok((b, c.denied)),
            _ => Err(Failure::Changed),
        }
    }

    /// Ends the record of a run whose process is gone. What waited still waits, what was
    /// answered stays.
    fn bury(&self, held: &Lock, paths: &Paths, place: &Place) -> Result<()> {
        let run: Option<RunRecord> = place.read(&place.run()).ok().flatten();
        let alive = place.held(&place.run_lock());
        if let Some(r) = run.as_ref().filter(|r| r.phase.lives() && !alive) {
            end(
                held,
                paths,
                place,
                r,
                Phase::Failed,
                Some(Failure::Lost),
                (self.clock)(),
            )?;
        }
        // The private record may be gone too.
        if let Some(o) = owner::of(&paths.file).filter(|o| o.over.is_none() && !alive) {
            owner::release(held, paths, &o.run, (self.clock)())?;
        }
        Ok(())
    }

    /// Says that a window of `file` is open, until the file is dropped. Only for a document that
    /// has an agent: opening a window alone leaves nothing behind.
    pub fn window(&self, file: &Path) -> Option<File> {
        let place = self.home.place(file).ok()?;
        if !place.binding().exists() {
            return None;
        }
        let f = place.open(&place.window_lock()).ok()?;
        f.lock_shared().ok()?;
        Some(f)
    }
}

/// The agent of a document, checked now.
struct Known {
    binding: Binding,
    terms: Terms,
    agreed: bool,
    conversation: bool,
}

fn unfit(e: binding::Unfit) -> Unfit {
    match e {
        binding::Unfit::Program(p) => Unfit::Program(p),
        binding::Unfit::Directory(d) => Unfit::Directory(d),
        other => Unfit::Limits(other.to_string()),
    }
}

/// What the person reads before they allow it.
fn terms(b: &Binding, c: Conditions) -> Terms {
    let edits = b.access == Access::Edit;
    let mut actions = match b.agent {
        Kind::Claude if edits => vec![Action::ReadFolder, Action::EditFolder, Action::Commands],
        Kind::Claude => vec![Action::ReadFolder, Action::Commands],
        Kind::Codex => vec![Action::ReadAll, Action::EditFolder, Action::Sandbox],
        Kind::Other => vec![Action::Own(edits)],
    };
    if !c.denied.is_empty() {
        actions.push(Action::Never(c.denied));
    }
    if !b.pass_env.is_empty() {
        actions.push(Action::Variables(b.pass_env.clone()));
    }
    Terms {
        agent: b.name.clone(),
        program: PathBuf::from(&b.program),
        real: c.real,
        directory: PathBuf::from(&b.directory),
        actions,
        mark: c.mark,
    }
}

/// Keeps the record, and adds a line to the log when the phase is another one.
pub(super) fn write(place: &Place, r: &RunRecord) -> io::Result<()> {
    const MOST: usize = 200;
    let was: Option<RunRecord> = place.read(&place.run()).ok().flatten();
    place.write(&place.run(), r)?;
    if was.is_some_and(|w| (&w.id, w.phase) == (&r.id, r.phase)) {
        return Ok(());
    }
    let line = Logged {
        at: r.at,
        run: &r.id,
        phase: r.phase,
        failure: r.failure,
        code: r.code,
    };
    let old = store::read_private(&place.log()).ok().flatten().unwrap_or_default();
    let lines: Vec<&str> = old.lines().collect();
    let mut text = lines[lines.len().saturating_sub(MOST)..].join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&serde_json::to_string(&line)?);
    text.push('\n');
    store::write_private(&place.log(), &text)
}

/// Ends run `r`: the record, then the document's owner.
pub(super) fn end(
    held: &Lock,
    paths: &Paths,
    place: &Place,
    r: &RunRecord,
    phase: Phase,
    failure: Option<Failure>,
    now: i64,
) -> io::Result<()> {
    let r = RunRecord {
        phase,
        at: now,
        failure: failure.map(Reason::from),
        code: match failure {
            Some(Failure::Other(code)) => code,
            _ => None,
        },
        ..r.clone()
    };
    write(place, &r)?;
    let _ = std::fs::remove_file(place.stop());
    owner::release(held, paths, &r.id, now)
}

/// An id no other run has.
fn new_id(now: i64) -> String {
    let mut h = std::hash::RandomState::new().build_hasher();
    h.write_i64(now);
    h.write_u32(std::process::id());
    format!("r{:016x}", h.finish())
}

/// `folio agent serve`: with no terminal, no output, and the lock as its stdin, so there is no
/// moment when nobody holds it.
fn serve(folio: &Path, env: &Env, file: &Path, id: &str, lock: File) -> io::Result<()> {
    let mut child = Command::new(folio)
        .args(["agent", "serve"])
        .arg("--run")
        .arg(id)
        .arg("--")
        .arg(file)
        .env_clear()
        .envs(env)
        .stdin(Stdio::from(lock))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Reaps it when it ends before this window does.
    std::thread::spawn(move || child.wait());
    Ok(())
}
