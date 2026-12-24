//! The agent's side of the queue (SPEC §5): `wait`, `review` and `working`. Both readers
//! poll with [`Reader`]; here is the clock, the printing and the end of a run.

use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;

use super::ops::word;
use crate::host::{self, Event, EventKind, HostError, Me, Reader, Result};

const POLL: Duration = Duration::from_millis(150);

pub fn wait(file: &Path, since: Option<u64>, timeout: u64, json: bool) -> Result<i32> {
    let me = Me::from_env();
    // folio watches for an agent the person called, and calls it again when something comes.
    let timeout = if me.called() { 0 } else { timeout };
    let deadline = Instant::now() + Duration::from_secs(timeout);
    let mut reader = Reader::wait(file, since).by(me);
    loop {
        let found = reader.poll(host::now())?;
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
    let mut out = io::stdout().lock();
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
        .or_else(|| e.suggestion.as_ref().map(ToString::to_string))
        .or_else(|| e.thread.as_ref().map(ToString::to_string))
        .or_else(|| e.block.clone())
        .unwrap_or_default();
    let part = host::events::part_name(e.part, e.option.as_ref());
    let quote = e.quote.as_ref().map(|q| format!(" «{q}»")).unwrap_or_default();
    let text = e.text.as_ref().map(|t| format!(": {t}")).unwrap_or_default();
    let work = match (e.activation, e.state) {
        (Some(n), Some(state)) => format!(" {n} {}", word(state)),
        _ => String::new(),
    };
    format!("{} {} {what}{work}{part}{quote}{text}", e.id, word(e.event))
}

/// Prints events as JSON lines until `done`, then the result; also stops when `stop` is set
/// (the window closed, a signal), after one last look. However it ends, the window hears that
/// nobody watches any more. When the person called another agent the last line is `taken`; a
/// called agent gets what waits, and its stream ends.
pub fn stream(file: &Path, resume: Option<u64>, stop: &AtomicBool) -> Result<i32> {
    let me = Me::from_env();
    if me.called() {
        stop.store(true, Ordering::SeqCst);
    }
    let mut reader = Reader::stream(file, resume).by(me);
    let out = follow(file, &mut reader, stop);
    if let Err(HostError::Taken(why)) = &out {
        let _ = say(&json!({"event": "taken", "cursor": reader.cursor(), "text": why}).to_string());
    }
    let stopped = reader.stop(host::now());
    let code = out?;
    stopped?;
    Ok(code)
}

fn follow(file: &Path, reader: &mut Reader, stop: &AtomicBool) -> Result<i32> {
    loop {
        let stopping = stop.load(Ordering::SeqCst);
        for e in reader.poll(host::now())? {
            if say(&serde_json::to_string(&e).unwrap_or_default()).is_err() {
                // Whoever read the events is gone; this one was not delivered.
                return Ok(0);
            }
            reader.delivered(&e)?;
            if e.event == EventKind::Done {
                let doc = host::read(file)?.doc;
                let result = json!({"event": "result", "cursor": e.id, "result": doc.outcome()});
                let _ = say(&result.to_string());
                return Ok(0);
            }
        }
        if stopping {
            return Ok(0);
        }
        std::thread::sleep(POLL);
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

pub fn review(file: &Path, context: Option<&Path>, no_window: bool, resume: Option<u64>) -> Result<i32> {
    host::read(file)?;
    if let Some(c) = context
        && !c.exists()
    {
        return Err(host::HostError::Missing(c.to_path_buf()));
    }
    if no_window || resume.is_some() || Me::from_env().called() {
        return stream(file, resume, &*asked_to_end()?);
    }
    let stop = AtomicBool::new(false);
    let look = crate::cli::LookArgs::default();
    crate::open_window(file, true, &look, || stream(file, resume, &stop), &stop)
}

pub fn working(file: &Path, to: &str, note: Option<&str>) -> Result<i32> {
    let to = to
        .parse()
        .map_err(|_| host::HostError::Usage(format!("{to} is not a message id like t0001.1")))?;
    host::working_as(&Me::from_env(), file, &to, note, host::now())?;
    Ok(0)
}
