//! The agent's side of the queue (SPEC §5): `wait`, `review` and `working`. Both readers
//! poll the file and the event log; a question typed in a plain editor gets its event here.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use serde_json::json;

use crate::host::{self, Event, EventKind, Paths, Result, events, status};

const POLL: Duration = Duration::from_millis(150);

/// What changes when someone writes: the file and the log, by length and time.
fn stamp(paths: &Paths) -> Vec<Option<(u64, SystemTime)>> {
    [&paths.file, &paths.events()]
        .iter()
        .map(|p| {
            std::fs::metadata(p)
                .ok()
                .and_then(|m| Some((m.len(), m.modified().ok()?)))
        })
        .collect()
}

/// The pending questions' events, and `done` for a done document: what a reader with no
/// cursor gets first.
fn first_events(file: &Path) -> Result<Vec<Event>> {
    let doc = host::read(file)?.doc;
    let log = events::read(&Paths::of(file).events());
    if doc.done() {
        return Ok(log
            .into_iter()
            .rev()
            .find(|e| e.event == EventKind::Done)
            .into_iter()
            .collect());
    }
    let mut out: Vec<Event> = Vec::new();
    for p in events::pending(&doc) {
        if let Some(e) = log.iter().rev().find(|e| e.message.as_ref() == Some(&p.message)) {
            out.push(e.clone());
        }
    }
    out.sort_by_key(|e| e.id);
    Ok(out)
}

/// One poll: reconcile when something changed, note that the agent listens.
fn poll(file: &Path, paths: &Paths, last: &mut Vec<Option<(u64, SystemTime)>>) -> Result<()> {
    let now = stamp(paths);
    if *last != now {
        host::reconcile(file, host::now())?;
        *last = stamp(paths);
    }
    status::seen(paths, host::now())?;
    Ok(())
}

pub fn wait(file: &Path, since: Option<u64>, timeout: u64, json: bool) -> Result<i32> {
    let paths = Paths::of(file);
    let deadline = Instant::now() + Duration::from_secs(timeout);
    let mut last = Vec::new();
    let mut cursor = since;
    loop {
        poll(file, &paths, &mut last)?;
        let (found, end) = match cursor {
            Some(c) => host::events_since(file, Some(c)),
            None => (first_events(file)?, host::events_since(file, Some(u64::MAX)).1),
        };
        let end = end.max(cursor.unwrap_or(0));
        if !found.is_empty() || Instant::now() >= deadline {
            let cursor = found.iter().map(|e| e.id).max().unwrap_or(0).max(end);
            print_events(&found, cursor, json);
            return Ok(0);
        }
        cursor = Some(end);
        std::thread::sleep(POLL);
    }
}

fn print_events(found: &[Event], cursor: u64, json: bool) {
    if json {
        println!("{}", json!({"cursor": cursor, "events": found}));
        return;
    }
    for e in found {
        println!("{}", line(e));
    }
    println!("cursor {cursor}");
}

/// An event in one line for a person or a log.
fn line(e: &Event) -> String {
    let kind = serde_json::to_value(e.event).unwrap_or_default();
    let what = e
        .message
        .as_ref()
        .map(ToString::to_string)
        .or_else(|| e.suggestion.as_ref().map(ToString::to_string))
        .or_else(|| e.thread.as_ref().map(ToString::to_string))
        .or_else(|| e.block.clone())
        .unwrap_or_default();
    let quote = e.quote.as_ref().map(|q| format!(" «{q}»")).unwrap_or_default();
    let text = e.text.as_ref().map(|t| format!(": {t}")).unwrap_or_default();
    format!("{} {} {what}{quote}{text}", e.id, kind.as_str().unwrap_or(""))
}

/// Prints events as JSON lines from `resume` (or the pending questions) until `done`, then
/// the result; also stops when `stop` is set (the window closed), after one last look.
pub fn stream(file: &Path, resume: Option<u64>, stop: &AtomicBool) -> Result<i32> {
    let paths = Paths::of(file);
    let mut last = Vec::new();
    let mut cursor = resume;
    loop {
        let stopping = stop.load(Ordering::SeqCst);
        poll(file, &paths, &mut last)?;
        let (found, end) = match cursor {
            Some(c) => host::events_since(file, Some(c)),
            None => (first_events(file)?, host::events_since(file, Some(u64::MAX)).1),
        };
        for e in &found {
            println!("{}", serde_json::to_string(e).unwrap_or_default());
            if e.event == EventKind::Done {
                let doc = host::read(file)?.doc;
                println!(
                    "{}",
                    json!({"event": "result", "cursor": e.id, "result": doc.outcome()})
                );
                return Ok(0);
            }
        }
        cursor = Some(
            found
                .iter()
                .map(|e| e.id)
                .max()
                .unwrap_or(0)
                .max(end)
                .max(cursor.unwrap_or(0)),
        );
        if stopping {
            return Ok(0);
        }
        std::thread::sleep(POLL);
    }
}

pub fn review(file: &Path, context: Option<&Path>, no_window: bool, resume: Option<u64>) -> Result<i32> {
    host::read(file)?;
    if let Some(c) = context
        && !c.exists()
    {
        return Err(host::HostError::Missing(c.to_path_buf()));
    }
    let stop = AtomicBool::new(false);
    if no_window || resume.is_some() {
        return stream(file, resume, &stop);
    }
    let look = crate::cli::LookArgs::default();
    crate::open_window(file, true, &look, || stream(file, resume, &stop), &stop)
}

pub fn working(file: &Path, to: &str, note: Option<&str>) -> Result<i32> {
    let to = to
        .parse()
        .map_err(|_| host::HostError::Usage(format!("{to} is not a message id like t0001.1")))?;
    host::working(file, &to, note, host::now())?;
    Ok(0)
}
