//! The agent's side of the queue (SPEC §5): `wait`, `review` and `working`. Both readers
//! poll with [`Reader`]; here is the clock, the printing and the end of a run.

use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;

use super::ops::word;
use super::{Notes, listed};
use crate::host::{self, DocFile, Event, EventKind, HostError, Me, Reader, Result};

const POLL: Duration = Duration::from_millis(150);

pub fn wait(file: &DocFile, since: Option<u64>, timeout: u64, json: bool) -> Result<i32> {
    let me = Me::from_env();
    // folio watches for an agent the person called, and calls it again when something comes.
    let timeout = if me.called() { 0 } else { timeout };
    let deadline = Instant::now() + Duration::from_secs(timeout);
    let mut reader = Reader::wait(file, since).by(me);
    listed(&Ok(file.clone()), None);
    let mut notes = Notes::default();
    loop {
        let found = reader.poll(host::now())?;
        notes.say(file);
        if !found.is_empty() || Instant::now() >= deadline {
            print_events(&found, reader.cursor(), json)?;
            for e in &found {
                reader.delivered(e)?;
            }
            if found.iter().any(|e| e.event == EventKind::Done) {
                reader.stop(host::now())?;
            }
            return Ok(0);
        }
        std::thread::sleep(POLL);
    }
}

/// Prints and flushes: what is not out was not delivered.
fn say(line: &str) -> io::Result<()> {
    say_to(&mut io::stdout(), line)
}

fn say_to(out: &mut dyn Write, line: &str) -> io::Result<()> {
    writeln!(out, "{line}")?;
    out.flush()
}

fn print_events(found: &[Event], cursor: u64, json: bool) -> io::Result<()> {
    if json {
        return say(&json!({"cursor": cursor, "events": found}).to_string());
    }
    for e in found {
        say(&line(e))?;
    }
    say(&format!("cursor {cursor}"))
}

/// An event in one line for a person or a log.
fn line(e: &Event) -> String {
    let what = e
        .message
        .as_ref()
        .map(ToString::to_string)
        .or_else(|| e.block.clone().filter(|_| e.action.is_some()))
        .or_else(|| e.suggestion.as_ref().map(ToString::to_string))
        .or_else(|| e.thread.as_ref().map(ToString::to_string))
        .or_else(|| e.block.clone())
        .unwrap_or_default();
    let part = host::events::part_name(e.part, e.option.as_ref());
    let quote = e.quote.as_ref().map(|q| format!(" «{q}»")).unwrap_or_default();
    let quote = quote + &host::events::selected_words(e.selected.as_ref());
    let text = e.text.as_ref().map(|t| format!(": {t}")).unwrap_or_default();
    let work = match (e.activation, e.state) {
        (Some(n), Some(state)) => format!(" {n} {}", word(state)),
        _ => String::new(),
    };
    let back = match (e.undoes, e.entry) {
        (Some(id), _) => format!(": takes back {}, event {id}", word(e.action)),
        (None, Some(version)) => format!(": version {version}"),
        _ => String::new(),
    };
    let void = e
        .superseded
        .map(|id| format!(" (void since event {id})"))
        .unwrap_or_default();
    format!("{} {} {what}{work}{part}{quote}{text}{back}{void}", e.id, word(e.event))
}

/// Prints events as JSON lines until `done`, then the result; also stops when `stop` is set
/// (a signal), after one last look. However it ends, the window hears that nobody watches any
/// more. When the person called another agent the last line is `taken`; a called agent gets what
/// waits, and its stream ends.
pub fn stream(file: &DocFile, resume: Option<u64>, stop: &AtomicBool) -> Result<i32> {
    let me = Me::from_env();
    let once = me.called();
    let stopping = || once || stop.load(Ordering::SeqCst);
    stream_to(file, resume, me, &mut io::stdout(), stopping)
}

fn stream_to(
    file: &DocFile,
    resume: Option<u64>,
    me: Me,
    out: &mut dyn Write,
    stopping: impl FnMut() -> bool,
) -> Result<i32> {
    let mut reader = Reader::stream(file, resume).by(me);
    let end = follow(file, &mut reader, out, stopping);
    if let Err(HostError::Taken(why)) = &end {
        let taken = json!({"event": "taken", "cursor": reader.cursor(), "text": why});
        let _ = say_to(out, &taken.to_string());
    }
    let stopped = reader.stop(host::now());
    let code = end?;
    stopped?;
    Ok(code)
}

fn follow(file: &DocFile, reader: &mut Reader, out: &mut dyn Write, mut stopping: impl FnMut() -> bool) -> Result<i32> {
    let mut notes = Notes::default();
    loop {
        let last = stopping();
        let found = reader.poll(host::now())?;
        notes.say(file);
        for e in found {
            if say_to(out, &serde_json::to_string(&e).unwrap_or_default()).is_err() {
                // Whoever read the events is gone; this one was not delivered.
                return Ok(0);
            }
            reader.delivered(&e)?;
            if e.event == EventKind::Done {
                let doc = host::document(file)?;
                let result = json!({"event": "result", "cursor": e.id, "result": doc.outcome()});
                let _ = say_to(out, &result.to_string());
                return Ok(0);
            }
        }
        if last {
            return Ok(0);
        }
        std::thread::sleep(POLL);
    }
}

/// The window of a review: a process of its own, so that the review ends at Done, its reader has
/// the whole result, and the person goes on with the tasks.
pub trait Beside {
    /// The window is closed: `Ok` by the person, else why it ended.
    fn ended(&mut self) -> Option<std::result::Result<(), String>>;
    fn close(&mut self);
}

/// Streams to `out` beside a window. It ends at Done at once and leaves the window; a closed
/// window ends it, and a signal (`stop`) ends both. Where the stream ended by itself (nobody
/// reads it, another agent answers now) the person keeps the window.
pub fn beside(file: &DocFile, window: &mut dyn Beside, stop: &AtomicBool, out: &mut dyn Write) -> Result<i32> {
    let mut ended = None;
    let code = stream_to(file, None, Me::from_env(), out, || {
        ended = window.ended();
        ended.is_some() || stop.load(Ordering::SeqCst)
    });
    if ended.is_none() && stop.load(Ordering::SeqCst) {
        window.close();
    }
    match ended {
        Some(Err(why)) => {
            let words = format!("the window ended ({why}); `folio open` shows why");
            code.and(Err(HostError::Refused(words)))
        }
        _ => code,
    }
}

/// The window as a child of this process, with nothing of its input and output: who reads this
/// process to its end does not wait for the window.
#[cfg(feature = "window")]
struct Child(std::process::Child);

#[cfg(feature = "window")]
impl Child {
    fn open(file: &DocFile) -> Result<Child> {
        use std::process::{Command, Stdio};
        // Before the window runs: until it says which version it is, it looks like an older folio
        // that keeps its files next to a document nobody has used yet.
        drop(host::store::lock(file, host::now())?);
        let mut c = Command::new(std::env::current_exe()?);
        c.args(["open", "--review", "--"]).arg(file.given());
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        Ok(c.spawn().map(Child)?)
    }
}

#[cfg(feature = "window")]
impl Beside for Child {
    fn ended(&mut self) -> Option<std::result::Result<(), String>> {
        match self.0.try_wait() {
            Ok(None) => None,
            Ok(Some(s)) if s.success() => Some(Ok(())),
            Ok(Some(s)) => Some(Err(s.to_string())),
            Err(e) => Some(Err(e.to_string())),
        }
    }

    fn close(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Set when the process is asked to end (Claude Code's Monitor ends its command so).
fn asked_to_end() -> io::Result<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    #[cfg(unix)]
    for signal in [
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGHUP,
    ] {
        signal_hook::flag::register(signal, stop.clone())?;
    }
    Ok(stop)
}

pub fn review(file: &DocFile, context: Option<&Path>, no_window: bool, resume: Option<u64>) -> Result<i32> {
    if let Some(c) = context
        && !c.exists()
    {
        return Err(host::HostError::Missing(c.to_path_buf()));
    }
    let window = !no_window && resume.is_none() && !Me::from_env().called();
    listed(&Ok(file.clone()), window.then(host::now));
    let stop = asked_to_end()?;
    if !window {
        return stream(file, resume, &stop);
    }
    #[cfg(feature = "window")]
    return beside(file, &mut Child::open(file)?, &stop, &mut io::stdout());
    #[cfg(not(feature = "window"))]
    {
        eprintln!("folio: this build has no window; printing events only (as --no-window)");
        stream(file, resume, &stop)
    }
}

pub fn working(file: &DocFile, to: &str, note: Option<&str>) -> Result<i32> {
    let to = to
        .parse()
        .map_err(|_| host::HostError::Usage(format!("{to} is not a message id like t0001.1")))?;
    host::working_as(&Me::from_env(), file, &to, note, host::now())?;
    Ok(0)
}
