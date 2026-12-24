//! What the agent does with the person's choices and questions, and whether it listens: the
//! file host, the event stream, the status file and the window's snapshot, each test on its
//! own document with its own clock; `agent_state/cli.rs` runs the real command, and
//! `agent_state/docs.rs` holds the skill and the docs to it.

#[path = "agent_state/cli.rs"]
mod cli;
mod common;
#[path = "agent_state/docs.rs"]
mod docs;
#[cfg(feature = "window")]
#[path = "agent_state/window.rs"]
mod window;

use std::path::{Path, PathBuf};

use folio::host::picks::{self, Said};
use folio::host::status::{self, Status};
use folio::host::{self, Event, EventKind, Paths, Reader};
use folio_core::{Content, ContentVersion, Kind, MessageId, MessageKind, Op, ThreadId};
use rstest::rstest;

const DOC: &str = "---
folio: 1
title: Notes with no network
state: open
---

## Goal {#goal}

Notes open with no network.

## Store {#store .decision by=agent}

Where do notes live?

- [x] a) SQLite {rec}
- [ ] b) Files
- own:

One store.

## Sync {#sync .decision by=agent}

When do notes sync?

- [x] a) At start {rec}
- [ ] b) By hand
- own:

## Colour {#colour .decision by=agent}

Which colour?

- [x] a) Blue {rec}
- [ ] b) Green
- own:

## Steps {#steps depends_on=store,sync,goal}

1. Make a table.

## Risks {#risks depends_on=store}

A full disk.
";

/// When each test begins.
const T: i64 = 1_000;

pub struct Doc {
    _dir: tempfile::TempDir,
    pub file: PathBuf,
}

pub fn doc() -> Doc {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plan.md");
    host::replace(&file, DOC).unwrap();
    Doc { _dir: dir, file }
}

pub fn pick(block: &str, option: usize) -> Op {
    let (block, base) = (block.into(), None);
    Op::person(Kind::Pick { block, option, base })
}

pub fn own(block: &str, text: &str) -> Op {
    let (block, text, base) = (block.into(), text.into(), None);
    Op::person(Kind::Own { block, text, base })
}

pub fn ask(block: &str, text: &str) -> Op {
    Op::person(Kind::Ask {
        thread: None,
        block: block.into(),
        range: None,
        text: text.into(),
        kind: MessageKind::Question,
    })
}

pub fn q(thread: u32) -> MessageId {
    MessageId::new(ThreadId::from_number(thread).unwrap(), 1)
}

impl Doc {
    pub fn dir(&self) -> &Path {
        self.file.parent().unwrap()
    }

    /// Applies the op and returns its one event's id.
    pub fn event(&self, op: Op, at: i64) -> u64 {
        let events = host::apply(&self.file, op, at).unwrap().events;
        assert_eq!(events.len(), 1, "{events:?}");
        events[0].id
    }

    pub fn status(&self) -> Status {
        status::read(&Paths::of(&self.file))
    }

    pub fn text(&self) -> String {
        std::fs::read_to_string(&self.file).unwrap()
    }

    fn version(&self, block: &str) -> ContentVersion {
        host::load(&self.file).unwrap().versions[block]
    }

    fn revise(&self, block: &str, text: &str, at: i64) {
        let op = Op::agent(Kind::Revise {
            block: block.into(),
            base: self.version(block),
            content: Content::Text { text: text.into() },
            depends_on: None,
            heading: None,
        });
        host::apply(&self.file, op, at).unwrap();
    }

    pub fn ack(&self, block: &str, event: u64, at: i64) -> host::Result<()> {
        picks::working(&self.file, block, event, &Said::default(), at)
    }

    pub fn rewrites(&self, block: &str, event: u64, rewrite: &[&str], at: i64) -> host::Result<()> {
        let rewrite: Vec<String> = rewrite.iter().map(|b| b.to_string()).collect();
        let said = Said {
            rewrite: &rewrite,
            ..Said::default()
        };
        picks::working(&self.file, block, event, &said, at)
    }

    pub fn complete(&self, block: &str, event: u64, at: i64) -> host::Result<()> {
        let said = Said {
            complete: true,
            ..Said::default()
        };
        picks::working(&self.file, block, event, &said, at)
    }

    /// The blocks that hold Done until they are rewritten.
    fn marked(&self) -> Vec<String> {
        host::load(&self.file).unwrap().readiness.rewriting
    }

    fn done(&self, at: i64) -> host::Result<host::Applied> {
        host::apply(&self.file, Op::person(Kind::Done { at }), at)
    }

    /// The blocks the agent rewrites for the choice of `block`.
    fn work(&self, block: &str) -> Option<Vec<String>> {
        self.status().picks[block].work.as_ref().map(|w| w.blocks.clone())
    }
}

fn ids(events: &[Event]) -> Vec<(u64, bool)> {
    events.iter().map(|e| (e.id, e.again)).collect()
}

#[test]
fn every_choice_is_its_own_event_with_the_blocks_it_asks_to_rewrite() {
    let d = doc();
    let mut events = Vec::new();
    // The agent's option confirmed, then three choices in one second.
    for op in [
        pick("store", 0),
        own("store", "On paper"),
        pick("store", 1),
        pick("colour", 1),
    ] {
        events.extend(host::apply(&d.file, op, T).unwrap().events);
    }
    let all: Vec<_> = events
        .iter()
        .map(|e| (e.id, e.event, e.text.as_deref().unwrap(), e.rewrite.join(",")))
        .collect();
    assert_eq!(
        all,
        [
            (1, EventKind::Pick, "SQLite", String::new()),
            (2, EventKind::Pick, "On paper", "steps,risks".into()),
            (3, EventKind::Pick, "Files", "steps,risks".into()),
            (4, EventKind::Pick, "Green", String::new()),
        ]
    );
    assert_eq!(host::events_since(&d.file, None), (events, 4));
    let same = host::apply(&d.file, pick("colour", 1), T).unwrap();
    assert!(same.events.is_empty(), "the person's own choice again is no new choice");
}

#[test]
fn a_new_choice_starts_from_nothing_and_the_old_event_is_refused() {
    let d = doc();
    let first = d.event(pick("store", 1), T);
    d.rewrites("store", first, &["steps"], T + 1).unwrap();
    let second = d.event(own("store", "On paper"), T + 2);
    assert!(d.status().picks.is_empty(), "{:?}", d.status());
    let before = (d.text(), d.status());
    for late in [
        d.ack("store", first, T + 3),
        d.rewrites("store", first, &["steps"], T + 3),
        d.complete("store", first, T + 3),
    ] {
        let e = late.unwrap_err();
        assert_eq!(e.exit_code(), 5, "{e}");
        assert!(e.to_string().contains(&format!("event {second}")), "{e}");
    }
    assert_eq!((d.text(), d.status()), before, "a refused call wrote something");
    d.ack("store", second, T + 4).unwrap();
    assert_eq!(d.status().picks["store"].event, second);
}

#[rstest]
#[case::no_such_block("nowhere", 1, &[], 3)]
#[case::a_text_block("steps", 1, &[], 4)]
#[case::no_such_event("store", 99, &[], 3)]
#[case::another_decision("sync", 1, &[], 4)]
#[case::a_question("store", 2, &[], 4)]
#[case::a_block_that_does_not_depend("store", 1, &["steps", "goal"], 4)]
#[case::the_decision_itself("store", 1, &["store"], 4)]
#[case::no_such_dependent("store", 1, &["steps", "nowhere"], 3)]
fn a_wrong_target_is_refused_with_nothing_written(
    #[case] block: &str,
    #[case] event: u64,
    #[case] rewrite: &[&str],
    #[case] code: i32,
) {
    let d = doc();
    d.event(pick("store", 1), T);
    d.event(ask("goal", "why?"), T);
    let before = (d.text(), d.status());
    let e = d.rewrites(block, event, rewrite, T + 1).unwrap_err();
    assert_eq!(e.exit_code(), code, "{e}");
    if rewrite.is_empty() {
        assert_eq!(d.complete(block, event, T + 1).unwrap_err().exit_code(), code);
    }
    assert_eq!((d.text(), d.status()), before);
}

#[test]
fn a_repeated_call_is_safe_and_nothing_undoes_a_completion() {
    let d = doc();
    let e = d.event(pick("store", 1), T);
    d.rewrites("store", e, &["steps", "steps"], T + 1).unwrap();
    d.ack("store", e, T + 50).unwrap();
    let p = d.status().picks["store"].clone();
    assert_eq!((p.acked, p.work.unwrap().at), (T + 1, T + 50));
    assert_eq!(
        d.work("store").unwrap(),
        ["steps"],
        "a bare repeat keeps the named blocks"
    );
    d.rewrites("store", e, &["risks"], T + 51).unwrap();
    assert_eq!(d.work("store").unwrap(), ["risks"], "a new list replaces the old one");
    d.complete("store", e, T + 60).unwrap();
    let after = (d.text(), d.status());
    d.complete("store", e, T + 70).unwrap();
    d.ack("store", e, T + 70).unwrap();
    d.rewrites("store", e, &["steps"], T + 70).unwrap();
    assert_eq!((d.text(), d.status()), after);
}

#[test]
fn each_revision_takes_its_block_off_the_work_and_the_last_one_opens_done() {
    let d = doc();
    let e = d.event(pick("store", 1), T);
    d.rewrites("store", e, &["steps", "risks"], T + 1).unwrap();
    assert!(d.done(T + 2).is_err());
    d.revise("steps", "1. Make a folder.", T + 3);
    assert_eq!(d.work("store").unwrap(), ["risks"]);
    assert_eq!(d.marked(), ["risks"]);
    assert!(d.done(T + 4).is_err(), "Done went through a block to rewrite");
    d.revise("risks", "A lost folder.", T + 5);
    assert_eq!(d.work("store"), None);
    assert!(
        d.status().picks["store"].completed.is_none(),
        "only the agent says it finished"
    );
    d.done(T + 6).unwrap();
}

#[test]
fn completing_with_no_edit_frees_the_blocks_and_touches_no_word_and_no_author() {
    let d = doc();
    let e = d.event(pick("store", 1), T);
    assert_eq!(d.marked(), ["steps", "risks"]);
    let marked = d.text();
    d.complete("store", e, T + 1).unwrap();
    assert_eq!(d.text(), marked.replace(" .rewrite", ""));
    assert!(d.status().rewrites.is_empty());
    let mut p = d.status().picks["store"].clone();
    assert_eq!((p.acked, p.completed.take(), p.work), (T + 1, Some(T + 1), None));
    d.done(T + 2).unwrap();
}

#[test]
fn a_block_two_choices_ask_for_stays_marked_until_both_are_settled() {
    let d = doc();
    let store = d.event(pick("store", 1), T);
    let sync = d.event(pick("sync", 1), T);
    d.complete("store", store, T + 1).unwrap();
    assert_eq!(d.marked(), ["steps"], "sync still asks for it");
    d.complete("sync", sync, T + 2).unwrap();
    assert!(d.marked().is_empty());

    // A revision settles what was asked before it, not what comes after.
    let store = d.event(pick("store", 0), T + 3);
    d.revise("steps", "1. Make a table again.", T + 4);
    let sync = d.event(pick("sync", 0), T + 5);
    d.complete("sync", sync, T + 6).unwrap();
    assert_eq!(d.marked(), ["risks"], "store asks for nothing more in steps");
    d.complete("store", store, T + 7).unwrap();
    d.done(T + 8).unwrap();
}

#[test]
fn a_mark_that_a_choice_did_not_make_survives_its_completion() {
    let d = doc();
    let edit = Op::person(Kind::Edit {
        block: "goal".into(),
        base: None,
        text: "Notes open on a train.".into(),
    });
    host::apply(&d.file, edit, T).unwrap();
    let e = d.event(pick("store", 1), T);
    d.complete("store", e, T + 1).unwrap();
    assert_eq!(d.marked(), ["steps"], "the changed goal asks for it");

    // Marked by hand in an editor before any choice.
    let d = doc();
    host::replace(&d.file, &DOC.replace("{#risks ", "{#risks .rewrite ")).unwrap();
    let e = d.event(pick("store", 1), T);
    d.complete("store", e, T + 1).unwrap();
    assert_eq!(d.marked(), ["risks"]);
}

#[test]
fn a_lost_status_file_keeps_what_the_log_knows() {
    let d = doc();
    let store = d.event(pick("store", 1), T);
    let sync = d.event(pick("sync", 1), T);
    std::fs::remove_file(Paths::of(&d.file).status()).unwrap();
    d.complete("store", store, T + 1).unwrap();
    assert_eq!(d.marked(), ["steps"]);
    d.complete("sync", sync, T + 2).unwrap();
    assert!(d.marked().is_empty());
}

#[test]
fn a_choice_with_nothing_to_rewrite_needs_no_word_of_the_agent_for_done() {
    let d = doc();
    let e = d.event(pick("colour", 1), T);
    assert!(d.marked().is_empty());
    d.done(T + 1).unwrap();
    assert_eq!(
        d.ack("colour", e, T + 2).unwrap_err().exit_code(),
        4,
        "the result stands"
    );
}

#[test]
fn a_choice_and_an_edit_by_hand_of_its_dependent_block_both_stay() {
    let d = doc();
    std::fs::write(&d.file, d.text().replace("A full disk.", "A full disk, by hand.")).unwrap();
    let e = d.event(pick("store", 1), T);
    assert!(d.text().contains("A full disk, by hand."));
    assert_eq!(d.marked(), ["steps", "risks"]);
    d.complete("store", e, T + 1).unwrap();
    assert!(d.text().contains("A full disk, by hand.") && d.marked().is_empty());
}

#[test]
fn reading_an_event_acknowledges_nothing_and_a_question_only_its_own_call() {
    let d = doc();
    d.event(ask("goal", "why?"), T);
    d.event(ask("risks", "and?"), T);
    d.event(pick("store", 1), T);
    let mut r = Reader::stream(&d.file, None);
    let found = r.poll(T + 1).unwrap();
    assert_eq!(ids(&found), [(1, false), (2, false), (3, false)]);
    found.iter().for_each(|e| r.delivered(e).unwrap());
    let s = d.status();
    assert_eq!((s.delivered, s.watcher.map(|w| w.at)), (Some(3), Some(T + 1)));
    assert!(s.acked.is_empty() && s.working.is_empty() && s.picks.is_empty() && s.active.is_none());

    host::working(&d.file, &q(1), Some("reads notes.rs"), T + 2).unwrap();
    host::working(&d.file, &q(1), None, T + 9).unwrap();
    let s = d.status();
    assert_eq!(s.acked, [("t0001.1".to_string(), T + 2)].into());
    assert_eq!(s.watcher.unwrap().at, T + 1, "the agent's word is no heartbeat");
    let answer = |n: u32| {
        Op::agent(Kind::Answer {
            thread: q(n).thread,
            to: Some(q(n)),
            text: "Because.".into(),
        })
    };
    host::apply(&d.file, answer(1), T + 10).unwrap();
    let s = d.status();
    assert!(s.acked.is_empty() && s.working.is_empty(), "{s:?}");
    assert_eq!(
        host::pending(&d.file).unwrap().len(),
        1,
        "the other question still waits"
    );
    host::working(&d.file, &q(1), Some("late"), T + 11).unwrap();
    assert!(d.status().working.is_empty(), "a call after the answer starts no work");
    let own_words = MessageId::new(q(1).thread, 2);
    assert_eq!(
        host::working(&d.file, &own_words, None, T + 12)
            .unwrap_err()
            .exit_code(),
        4
    );
}

#[test]
fn a_stream_says_an_unfinished_choice_again_once_after_each_start() {
    let d = doc();
    let store = d.event(pick("store", 1), T);
    let colour = d.event(pick("colour", 1), T);
    let mut first = Reader::stream(&d.file, None);
    assert_eq!(ids(&first.poll(T).unwrap()), [(store, false), (colour, false)]);
    for s in 1..400 {
        assert!(first.poll(T + s).unwrap().is_empty(), "said again at {s}");
    }
    d.ack("store", store, T + 400).unwrap();
    let sync = d.event(pick("sync", 1), T + 400);
    let mut second = Reader::stream(&d.file, Some(colour));
    assert_eq!(
        ids(&second.poll(T + 401).unwrap()),
        [(store, true), (colour, true), (sync, false)],
        "an acknowledged choice is unfinished too"
    );
    assert_eq!(second.cursor(), sync);
    assert!(second.poll(T + 402).unwrap().is_empty());
    for (block, e) in [("store", store), ("colour", colour)] {
        d.complete(block, e, T + 403).unwrap();
    }
    let mut third = Reader::stream(&d.file, Some(sync));
    assert_eq!(ids(&third.poll(T + 404).unwrap()), [(sync, true)]);
    // An older choice of the decision never comes back.
    let newer = d.event(own("sync", "Never"), T + 405);
    assert_eq!(ids(&third.poll(T + 405).unwrap()), [(newer, false)]);
    assert_eq!(
        ids(&Reader::stream(&d.file, Some(newer)).poll(T + 406).unwrap()),
        [(newer, true)]
    );
}

#[test]
fn a_wait_says_a_choice_again_until_the_agent_takes_it_and_when_it_leaves_it() {
    let d = doc();
    let e = d.event(pick("store", 1), T);
    let again = |at| ids(&Reader::wait(&d.file, Some(e)).poll(at).unwrap());
    assert_eq!(again(T), [(e, true)]);
    d.rewrites("store", e, &["steps"], T + 1).unwrap();
    assert_eq!(again(T + 120), []);
    assert_eq!(again(T + 121), [(e, true)], "no word for two minutes");
    assert_eq!(ids(&Reader::wait(&d.file, None).poll(T + 2).unwrap()), [(e, false)]);
    d.complete("store", e, T + 122).unwrap();
    assert_eq!(again(T + 900), []);
}

#[test]
fn a_heartbeat_tells_a_running_reader_from_a_stopped_and_a_lost_one() {
    let d = doc();
    let paths = Paths::of(&d.file);
    let watcher = || {
        let w = status::read(&paths).watcher.unwrap();
        (w.since, w.at, w.stopped)
    };
    let mut r = Reader::stream(&d.file, None);
    r.poll(T).unwrap();
    r.poll(T + 9).unwrap();
    assert_eq!(watcher(), (T, T, false), "a beat every ten seconds");
    r.poll(T + 10).unwrap();
    assert_eq!(watcher(), (T, T + 10, false));
    r.stop(T + 11).unwrap();
    assert_eq!(watcher(), (T, T + 11, true));
    // A second reader that still runs takes the end of the first one back.
    let mut other = Reader::wait(&d.file, Some(0));
    other.poll(T + 12).unwrap();
    assert_eq!(watcher(), (T + 12, T + 12, false));
    other.poll(T + 131).unwrap();
    assert_eq!(watcher(), (T + 12, T + 131, false));
    other.poll(T + 251).unwrap();
    assert_eq!(
        watcher(),
        (T + 251, T + 251, false),
        "two minutes with no beat are a break"
    );
}

#[test]
fn writers_at_the_same_time_lose_nothing_of_the_status() {
    let d = doc();
    let picks = [("store", 1), ("sync", 1), ("colour", 1)].map(|(b, o)| (b, d.event(pick(b, o), T)));
    for n in 0..5 {
        d.event(ask("goal", &format!("question {n}")), T);
    }
    std::thread::scope(|s| {
        let d = &d;
        for (block, e) in picks {
            s.spawn(move || d.ack(block, e, T + 1).unwrap());
        }
        for n in 1..=5 {
            s.spawn(move || host::working(&d.file, &q(n), Some("reads"), T + 1).unwrap());
        }
        for n in 0..4 {
            s.spawn(move || Reader::wait(&d.file, Some(n)).poll(T + 20 * n as i64).unwrap());
        }
        s.spawn(move || host::apply(&d.file, ask("risks", "one more"), T + 1).unwrap());
    });
    let s = d.status();
    assert_eq!((s.picks.len(), s.working.len(), s.acked.len()), (3, 5, 5));
    assert!(s.watcher.is_some());
    assert_eq!(host::events_since(&d.file, None).1, 9);
}

#[test]
fn a_status_of_folio_0_1_0_is_a_heartbeat_and_no_word_about_a_choice() {
    let d = doc();
    let e = d.event(pick("store", 1), T);
    let old = r#"{"last_seen": 1500, "working": {"t0001.1": {"note": "reads", "at": 1400}}}"#;
    std::fs::write(Paths::of(&d.file).status(), old).unwrap();
    let s = d.status();
    let w = s.watcher.as_ref().unwrap();
    assert_eq!((w.since, w.at, w.stopped), (1500, 1500, false));
    assert_eq!(s.working["t0001.1"].note, "reads");
    assert!(s.picks.is_empty() && s.acked.is_empty() && s.delivered.is_none());
    d.ack("store", e, 1501).unwrap();
    let text = std::fs::read_to_string(Paths::of(&d.file).status()).unwrap();
    assert!(!text.contains("last_seen") && text.contains("\"watcher\""), "{text}");
}
