//! The process that keeps a called agent (SPEC §5.1): it starts the program on what waits, sees
//! it to its end, and starts it again in the same conversation when something new comes. No
//! agent waits on its own: between two starts only folio watches the document.
//!
//! [`Runner::poll`] is one look at a time the caller gives; [`serve`] gives it the clock's.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use folio_core::Document;
use folio_ui::Failure;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};

use super::binding::{Binding, Kind, Place};
use super::call::{self, Calls, Phase, RunRecord, StopRecord};
use super::launch::{self, Start, Word};
use super::{DocFile, HostError, Me, Reader, Result, events, limits, picks, read, status, store};

/// With a window open the run waits this long for something new, in seconds.
pub const IDLE: i64 = 120;
/// With no window an agent that has nothing left gets this long to end by itself.
pub const LEAVES: i64 = 60;
/// An agent that says nothing at all for this long, with work left, is ended.
pub const STALLED: i64 = 30 * 60;
/// Asked to end, it gets this long before it is killed.
pub const GRACE: i64 = 5;
const POLL: Duration = Duration::from_millis(150);

/// Why the program is being ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Stopped,
    Idle,
    Failed(Failure),
}

/// One start of the program.
struct Turn {
    child: Child,
    words: Receiver<Word>,
    /// Outputs not read to their end yet.
    open: u8,
    /// Its conversation; `None`: it begins one.
    conversation: Option<String>,
    /// What it is asked, until it says that it keeps its limits.
    request: Option<(ChildStdin, String)>,
    started: bool,
    /// The conversation began in this turn.
    began: bool,
    /// What waited when it started.
    before: BTreeSet<String>,
    hint: Option<Failure>,
    failed: bool,
    /// Its last sign of life.
    spoke: i64,
    ending: Option<(i64, Why)>,
}

impl Turn {
    /// The program and everything it started that is still its group. Nothing else.
    fn signal(&self, signal: Signal) {
        if let Some(pid) = i32::try_from(self.child.id()).ok().and_then(Pid::from_raw) {
            let _ = kill_process_group(pid, signal);
        }
    }

    fn end(&mut self, why: Why, now: i64) {
        if self.ending.is_none() {
            self.ending = Some((now, why));
            self.signal(Signal::TERM);
        }
    }

    /// It ended by itself or was ended. Its id is still its own here, so what it left behind can
    /// be ended by the group.
    fn exited(&self) -> bool {
        let Some(pid) = i32::try_from(self.child.id()).ok().and_then(Pid::from_raw) else {
            return true;
        };
        let look = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        !matches!(waitid(WaitId::Pid(pid), look), Ok(None))
    }
}

/// A start whose program is gone, until the document says what came of it.
struct Ended {
    /// What waited when it started.
    before: BTreeSet<String>,
    /// The conversation began in this turn.
    began: bool,
    failure: Option<Failure>,
    /// It was ended because nothing was left to do.
    idle: bool,
    at: i64,
}

/// What a test does in a look, after the document was read and before the program is looked at.
pub type Between = Box<dyn FnMut() + Send>;

/// The keeper of one run.
pub struct Runner {
    calls: Calls,
    file: DocFile,
    place: Place,
    run: RunRecord,
    reader: Reader,
    turn: Option<Turn>,
    ended: Option<Ended>,
    between: Option<Between>,
    /// Since when nothing waits and nothing happens.
    quiet: i64,
    /// Words [`Runner::listen`] took for the next look.
    heard: Vec<Word>,
    stop: Arc<AtomicBool>,
}

impl Drop for Runner {
    fn drop(&mut self) {
        if let Some(t) = &mut self.turn {
            t.signal(Signal::KILL);
            let _ = t.child.wait();
        }
    }
}

impl Runner {
    /// The keeper of run `id`, which [`Calls::call`] began. Refused for any other one.
    pub fn new(calls: Calls, file: &DocFile, id: &str, now: i64) -> Result<Runner> {
        let place = calls.home.place(file)?;
        let run: Option<RunRecord> = place
            .read(&place.run())
            .map_err(|e| HostError::Refused(e.to_string()))?;
        let run = run
            .filter(|r| r.id == id && r.phase == Phase::Starting && place.held(&place.run_lock()))
            .ok_or_else(|| HostError::Refused("only folio's window starts a run".into()))?;
        let cursor = super::events_since(file, None).1;
        Ok(Runner {
            calls,
            file: file.clone(),
            place,
            reader: Reader::stream(file, Some(cursor)).by(Me::of_run(id)),
            run,
            turn: None,
            ended: None,
            between: None,
            quiet: now,
            heard: Vec::new(),
            stop: Arc::default(),
        })
    }

    /// Only for tests: `f` runs in every look at the moment [`Between`] names.
    pub fn with_between(mut self, f: Between) -> Runner {
        self.between = Some(f);
        self
    }

    pub fn phase(&self) -> Phase {
        self.run.phase
    }

    /// Set it to end the run in order (a signal came).
    pub fn stopper(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    /// Waits until the program says something or `up_to` passes.
    pub fn listen(&mut self, up_to: Duration) {
        let Some(t) = &mut self.turn else {
            std::thread::park_timeout(up_to);
            return;
        };
        if t.open == 0 {
            std::thread::park_timeout(up_to.min(Duration::from_millis(10)));
        } else if self.heard.is_empty()
            && let Ok(w) = t.words.recv_timeout(up_to)
        {
            self.heard.push(w);
        }
    }

    /// One look at `now`. True once the run is over.
    pub fn poll(&mut self, now: i64) -> Result<bool> {
        if !self.run.phase.lives() {
            return Ok(true);
        }
        // An editor may be half through a save: the next look reads it.
        let doc = self.reader.poll(now).ok().and_then(|_| self.document());
        if let Some(f) = &mut self.between {
            f();
        }
        let stopping = self.stop.load(Ordering::SeqCst) || self.asked_to_stop();
        if self.turn.is_some() {
            self.follow(now, doc.as_ref(), stopping)?;
        } else if let Some(e) = self.ended.take() {
            match stopping {
                true => self.over(Phase::Stopped, None, now)?,
                false => self.settle(e, doc.as_ref(), now)?,
            }
        } else {
            self.watch(now, doc.as_ref(), stopping)?;
        }
        Ok(!self.run.phase.lives())
    }

    /// The document, when it can be read. An empty file is a save that has only begun, not an
    /// ordinary document with nothing in it.
    fn document(&self) -> Option<Document> {
        let doc = read(&self.file).ok()?.doc;
        let whole = std::fs::metadata(&self.file).is_ok_and(|m| m.len() > 0);
        whole.then_some(doc)
    }

    fn asked_to_stop(&self) -> bool {
        let stop: Option<StopRecord> = self.place.read(&self.place.stop()).ok().flatten();
        stop.is_some_and(|s| s.run == self.run.id)
    }

    /// Everything that waits for the agent: questions, open instructions, unfinished choices.
    fn todo(&self, doc: &Document) -> BTreeSet<String> {
        let log = events::of(&self.file);
        let choices = picks::unfinished(doc, &log, &status::of(&self.file));
        events::pending(doc)
            .iter()
            .map(|p| format!("{} {}", p.message, p.activation.unwrap_or(0)))
            .chain(choices.iter().map(|e| format!("choice {}", e.id)))
            .collect()
    }

    /// Between two starts.
    fn watch(&mut self, now: i64, doc: Option<&Document>, stopping: bool) -> Result<()> {
        if stopping {
            return self.over(Phase::Stopped, None, now);
        }
        let Some(doc) = doc else {
            return match now - self.quiet >= IDLE {
                true => self.over(Phase::Failed, Some(Failure::Other(None)), now),
                false => Ok(()),
            };
        };
        if doc.done() {
            return self.over(Phase::Finished, None, now);
        }
        let todo = self.todo(doc);
        if !todo.is_empty() {
            return match self.start(todo, now) {
                Ok(()) => Ok(()),
                Err(f) => self.over(Phase::Failed, Some(f), now),
            };
        }
        if !self.place.shared(&self.place.window_lock()) || now - self.quiet >= IDLE {
            return self.leave(now);
        }
        self.at(Phase::Watching, now)
    }

    /// Ends the run when still nothing waits, so a question asked at this moment is not left.
    fn leave(&mut self, now: i64) -> Result<()> {
        let held = store::lock(&self.file, now)?;
        let doc = read(&self.file)?.doc;
        if doc.done() || self.todo(&doc).is_empty() {
            call::end(&held, &self.place, &self.run, Phase::Finished, None, now)?;
            self.run.phase = Phase::Finished;
        }
        Ok(())
    }

    /// Starts the program on what waits. What the person allowed is checked again right here.
    fn start(&mut self, before: BTreeSet<String>, now: i64) -> std::result::Result<(), Failure> {
        let (binding, conditions) = self.calls.allowed(&self.place)?;
        let conversation = match self.run.new_conversation {
            true => None,
            false => Some(binding.conversation.clone().ok_or(Failure::Conversation)?),
        };
        let start = Start {
            binding: &binding,
            conditions: &conditions,
            conversation: conversation.as_deref(),
            run: &self.run.id,
            folio: &self.calls.folio,
            env: &self.calls.env,
        };
        // A group of its own: a stop reaches what it started, and nothing else.
        let mut child = start.command().process_group(0).spawn().map_err(|e| match e.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => Failure::Program,
            _ => Failure::Other(e.raw_os_error()),
        })?;
        let (to, words) = channel();
        let (agent, access) = (binding.agent, binding.access);
        let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        if let (Some(o), Some(e)) = (stdout, stderr) {
            launch::listen(o, move |l| launch::stdout(agent, access, l), to.clone());
            launch::listen(e, launch::stderr, to);
        }
        let request = launch::request(&self.place.document, conversation.is_none());
        let mut turn = Turn {
            child,
            words,
            open: 2,
            conversation,
            request: stdin.map(|s| (s, request)),
            started: false,
            began: false,
            before,
            hint: None,
            failed: false,
            spoke: now,
            ending: None,
        };
        if agent != Kind::Other {
            ask(&mut turn);
        }
        self.turn = Some(turn);
        self.run.starts += 1;
        let phase = match self.run.phase {
            Phase::Starting => Phase::Starting,
            _ => Phase::Working,
        };
        self.note(phase, now).map_err(|_| Failure::Other(None))
    }

    fn hear(&mut self, w: Word, now: i64) {
        let Some(t) = &mut self.turn else { return };
        match w {
            Word::Alive => t.spoke = now,
            Word::Closed => t.open = t.open.saturating_sub(1),
            Word::Failed => t.failed = true,
            Word::Hint(f) => t.hint = Some(f),
            Word::Wrong => t.end(Why::Failed(Failure::Limits), now),
            Word::Started(id) => {
                let first = !std::mem::replace(&mut t.started, true);
                match &t.conversation {
                    Some(c) if *c != id => return t.end(Why::Failed(Failure::Conversation), now),
                    Some(_) => {}
                    None => {
                        t.conversation = Some(id.clone());
                        t.began = true;
                        if self.remember(Some(id), now).is_err()
                            && let Some(t) = &mut self.turn
                        {
                            return t.end(Why::Failed(Failure::Conversation), now);
                        }
                    }
                }
                if first {
                    self.turn.as_mut().into_iter().for_each(ask);
                    let _ = self.at(Phase::Working, now);
                }
            }
        }
    }

    /// The document's agent goes on in this conversation from now on; `None`: it has none.
    fn remember(&mut self, id: Option<String>, now: i64) -> Result<()> {
        let _held = store::lock(&self.file, now)?;
        let b: Option<Binding> = self
            .place
            .read(&self.place.binding())
            .map_err(|e| HostError::Refused(e.to_string()))?;
        let mut b = b.ok_or_else(|| HostError::Refused("the document has no agent".into()))?;
        if let Some(id) = &id {
            limits::conversation(b.agent, id).map_err(HostError::Refused)?;
        }
        self.run.new_conversation = id.is_none();
        b.conversation = id;
        self.place.write(&self.place.binding(), &b)?;
        Ok(call::write(&self.place, &self.run)?)
    }

    /// While the program runs.
    fn follow(&mut self, now: i64, doc: Option<&Document>, stopping: bool) -> Result<()> {
        for w in std::mem::take(&mut self.heard) {
            self.hear(w, now);
        }
        while let Some(w) = self.turn.as_ref().and_then(|t| t.words.try_recv().ok()) {
            self.hear(w, now);
        }
        let todo = doc.map(|d| if d.done() { BTreeSet::new() } else { self.todo(d) });
        if todo.as_ref().is_none_or(|t| !t.is_empty()) {
            self.quiet = now;
        }
        let window = self.place.shared(&self.place.window_lock());
        let active = status::of(&self.file).active;
        let Some(t) = &mut self.turn else { return Ok(()) };
        if stopping {
            t.end(Why::Stopped, now);
        }
        let limit = match (&todo, window) {
            // After Done it may take the work that remains, outside of the document.
            _ if doc.is_some_and(Document::done) => STALLED,
            (Some(w), true) if w.is_empty() => IDLE,
            (Some(w), false) if w.is_empty() => LEAVES,
            _ => STALLED,
        };
        let drained = if limit == STALLED { i64::MIN } else { self.quiet };
        let last = Some(t.spoke).max(active).max(Some(drained)).unwrap_or(now);
        if now - last >= limit {
            t.end(Why::Idle, now);
        }
        if t.ending.is_some_and(|(at, _)| now - at >= GRACE) {
            t.signal(Signal::KILL);
        }
        let ending = t.ending.is_some();
        if t.exited() {
            return self.ended(now);
        }
        if ending {
            self.at(Phase::Stopping, now)?;
        }
        Ok(())
    }

    /// The program ended, by itself or not.
    fn ended(&mut self, now: i64) -> Result<()> {
        let Some(t) = &mut self.turn else { return Ok(()) };
        t.signal(Signal::KILL);
        let code = t.child.wait()?.code();
        while let Some(t) = self.turn.as_ref().filter(|t| t.open > 0) {
            // A program that left its group may keep an output open: it is not waited for.
            let Ok(w) = t.words.recv_timeout(Duration::from_secs(2)) else {
                break;
            };
            self.hear(w, now);
        }
        let Some(t) = self.turn.take() else { return Ok(()) };
        let failure = match t.ending {
            Some((_, Why::Stopped)) => return self.over(Phase::Stopped, None, now),
            Some((_, Why::Failed(f))) => Some(f),
            Some((_, Why::Idle)) => None,
            None if t.failed || code != Some(0) => Some(t.hint.unwrap_or(Failure::Other(code))),
            // It never said within what limits it worked.
            None if !t.started => Some(Failure::Limits),
            None => None,
        };
        let ended = Ended {
            idle: matches!(t.ending, Some((_, Why::Idle))),
            before: t.before,
            began: t.began,
            failure,
            at: now,
        };
        // Its last words may have come after this look read the document.
        let doc = self.document();
        self.settle(ended, doc.as_ref(), now)
    }

    /// What came of a program that ended, by a document read after its end. One that cannot be
    /// read decides nothing: the next look tries again.
    fn settle(&mut self, e: Ended, doc: Option<&Document>, now: i64) -> Result<()> {
        let Some(doc) = doc else {
            if now - e.at >= IDLE {
                let why = e.failure.unwrap_or(Failure::Other(None));
                return self.over(Phase::Failed, Some(why), now);
            }
            self.ended = Some(e);
            return Ok(());
        };
        if doc.done() {
            return self.over(Phase::Finished, None, now);
        }
        let todo = self.todo(doc);
        let moved = todo.len() < e.before.len() || todo.difference(&e.before).next().is_some();
        if let Some(f) = e.failure {
            if e.began && !moved {
                // It may never have been kept: the next call begins another one.
                self.remember(None, now)?;
            }
            return self.over(Phase::Failed, Some(f), now);
        }
        if !todo.is_empty() && !moved {
            return self.over(Phase::Failed, Some(Failure::Unanswered), now);
        }
        // What came meanwhile starts it again at the next look.
        self.quiet = if e.idle { self.quiet } else { now };
        self.at(Phase::Watching, now)
    }

    fn over(&mut self, phase: Phase, failure: Option<Failure>, now: i64) -> Result<()> {
        let held = store::lock(&self.file, now)?;
        call::end(&held, &self.place, &self.run, phase, failure, now)?;
        self.run.phase = phase;
        Ok(())
    }

    /// Notes the phase when it is another one.
    fn at(&mut self, phase: Phase, now: i64) -> Result<()> {
        if self.run.phase != phase {
            self.note(phase, now)?;
        }
        Ok(())
    }

    fn note(&mut self, phase: Phase, now: i64) -> Result<()> {
        self.run.phase = phase;
        self.run.at = now;
        Ok(call::write(&self.place, &self.run)?)
    }
}

/// Gives the program its request and closes its stdin.
fn ask(t: &mut Turn) {
    if t.ending.is_none()
        && let Some((mut stdin, words)) = t.request.take()
    {
        // One that has ended already says why by itself.
        let _ = stdin.write_all(words.as_bytes());
    }
}

/// `folio agent serve`: keeps run `id` until it is over. It has no terminal and no window; a
/// signal to end stops its agent first.
pub fn serve(file: &DocFile, id: &str) -> Result<i32> {
    // Away from the terminal of the window: closing it does not end the run.
    let _ = rustix::process::setsid();
    let calls = Calls::from_env(file.home()).ok_or_else(|| HostError::Refused("folio's program is gone".into()))?;
    let mut r = Runner::new(calls, file, id, super::now())?;
    for signal in [
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGHUP,
    ] {
        signal_hook::flag::register(signal, r.stopper())?;
    }
    while !r.poll(super::now())? {
        r.listen(POLL);
    }
    Ok(0)
}
