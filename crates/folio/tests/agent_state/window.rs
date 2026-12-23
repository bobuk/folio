//! The window over the file host: what its line and its decisions say after the agent's
//! commands, at a time the test gives.

use folio::window::FileHost;
use folio_core::Kind;
use folio_ui::status::{self, Line, Step};
use folio_ui::{Host, Snapshot};

use super::*;

/// When the window opened.
const OPENED: i64 = T - 1_000;

fn snap(d: &Doc) -> Snapshot {
    FileHost::new(&d.file).snapshot()
}

fn line(d: &Doc, now: i64) -> Option<Line> {
    let s = snap(d);
    status::line(&s.document, &s.agent, OPENED, now)
}

fn step(d: &Doc, block: &str, now: i64) -> Step {
    status::step(&snap(d).agent.picks[block], now)
}

#[test]
fn a_choice_goes_through_its_states_and_a_new_one_starts_again() {
    let d = doc();
    assert!(
        snap(&d).agent.picks.is_empty(),
        "the agent's own option is no choice of the person"
    );
    let e = d.event(pick("store", 1), T);
    let mut r = Reader::stream(&d.file, None);
    for s in [0, 60, 119] {
        let found = r.poll(T + s).unwrap();
        found.iter().for_each(|e| r.delivered(e).unwrap());
        assert_eq!(line(&d, T + s), Some(Line::Awaiting(1)));
    }
    r.poll(T + 120).unwrap();
    assert_eq!(line(&d, T + 120), Some(Line::Silent(1)), "it polls, but says nothing");
    assert_eq!(step(&d, "store", T + 120), Step::Waiting);
    assert_eq!(snap(&d).agent.picks["store"].needs, ["steps", "risks"]);

    d.ack("store", e, T + 121).unwrap();
    assert_eq!(step(&d, "store", T + 121), Step::Seen(String::new()));
    d.rewrites("store", e, &["steps", "risks"], T + 122).unwrap();
    let both = vec!["steps".to_string(), "risks".to_string()];
    assert_eq!(step(&d, "store", T + 122), Step::Rewriting(both.clone()));
    let note = String::new();
    assert_eq!(line(&d, T + 122), Some(Line::Working { note, blocks: both }));
    d.revise("steps", "1. Make a folder.", T + 123);
    assert_eq!(step(&d, "store", T + 123), Step::Rewriting(vec!["risks".into()]));
    d.complete("store", e, T + 124).unwrap();
    assert_eq!(step(&d, "store", T + 124), Step::Complete);
    assert_eq!(line(&d, T + 124), Some(Line::Listening));

    d.event(own("store", "On paper"), T + 125);
    assert_eq!(step(&d, "store", T + 125), Step::Waiting);
    assert_eq!(line(&d, T + 125), Some(Line::Awaiting(1)));
}

#[test]
fn work_on_one_event_leaves_the_other_waiting() {
    let d = doc();
    let store = d.event(pick("store", 1), T);
    d.event(pick("colour", 1), T + 1);
    d.event(ask("goal", "why?"), T + 2);
    let mut r = Reader::stream(&d.file, None);
    r.poll(T + 3).unwrap();
    assert_eq!(line(&d, T + 3), Some(Line::Awaiting(3)));
    d.rewrites("store", store, &["steps"], T + 4).unwrap();
    assert_eq!(line(&d, T + 5), Some(Line::Busy(2)));
    assert_eq!(step(&d, "colour", T + 5), Step::Waiting);
    host::working(&d.file, &q(1), Some("reads notes.rs"), T + 6).unwrap();
    assert_eq!(line(&d, T + 7), Some(Line::Busy(1)));
    let s = snap(&d);
    let live = status::live(&s.document.threads[0], &s.agent, OPENED, T + 7);
    assert_eq!(live, Some(status::Live::Answering("reads notes.rs".into())));
}

#[test]
fn a_reader_that_ends_and_comes_back_shows_at_once() {
    let d = doc();
    let mut r = Reader::stream(&d.file, None);
    r.poll(T).unwrap();
    assert_eq!(line(&d, T + 1), Some(Line::Listening));
    r.stop(T + 2).unwrap();
    assert_eq!(line(&d, T + 2), Some(Line::Stopped));
    let e = d.event(pick("store", 1), T + 3);
    // Long after, the agent resumes from its cursor: it has two minutes from then.
    let mut back = Reader::stream(&d.file, Some(r.cursor()));
    assert_eq!(ids(&back.poll(T + 900).unwrap()), [(e, false)]);
    assert_eq!(line(&d, T + 901), Some(Line::Awaiting(1)));
    back.poll(T + 1_015).unwrap();
    assert_eq!(line(&d, T + 1_020), Some(Line::Silent(1)));
    d.ack("store", e, T + 1_021).unwrap();
    assert!(matches!(line(&d, T + 1_021), Some(Line::Working { .. })));
    // Killed: no word of an end, only no more heartbeats.
    d.complete("store", e, T + 1_022).unwrap();
    let beat = d.status().watcher.unwrap().at;
    assert_eq!(line(&d, beat + 200), Some(Line::Stopped));
}

#[test]
fn a_look_at_the_document_writes_nothing() {
    let d = doc();
    d.event(pick("store", 1), T);
    let files = || {
        let dir = std::fs::read_dir(d.dir().join(".folio")).unwrap();
        let mut all: Vec<_> = dir.map(|f| f.unwrap().path()).chain([d.file.clone()]).collect();
        all.sort();
        all.into_iter()
            .map(|p| (std::fs::read(&p).unwrap(), p))
            .collect::<Vec<_>>()
    };
    let before = files();
    for now in [T, T + 119, T + 120, T + 9_000] {
        line(&d, now);
        step(&d, "store", now);
    }
    assert!(before == files(), "opening the window wrote a file");
}

#[test]
fn a_done_document_has_no_line_and_an_open_one_again_has() {
    let d = doc();
    let mut r = Reader::stream(&d.file, None);
    r.poll(T).unwrap();
    d.done(T + 1).unwrap();
    r.stop(T + 2).unwrap();
    assert_eq!(line(&d, T + 3), None);
    host::apply(&d.file, folio_core::Op::person(Kind::Reopen), T + 4).unwrap();
    assert_eq!(
        line(&d, T + 5),
        Some(Line::Stopped),
        "nobody watches the reopened document"
    );
}
