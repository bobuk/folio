//! What the agent hears of a restore and an undo: the events in the log, in `wait` and in `review`
//! over real files, what comes again after a restart, and the work that is refused then.

mod common;

use std::io::{BufRead, BufReader, Lines};
use std::process::{Child, ChildStdout, Command, Stdio};

use common::folio;
use common::notes::*;
use folio::host::{Because, Event, EventKind, Reader};
use folio_core::{ActionKind, Kind};
use serde_json::{Value, json};

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_else(|e| panic!("{e}: {s}"))
}

impl Notes {
    /// `folio wait` now, after `since`.
    fn wait(&self, since: Option<u64>) -> Value {
        let since = since.map(|s| s.to_string());
        let mut args = vec!["wait", "plan.md", "--json", "--timeout", "0"];
        if let Some(s) = &since {
            args.extend(["--since", s]);
        }
        let r = folio(self.dir(), &args, None);
        assert_eq!(r.code, 0, "{}", r.err);
        json(&r.out)
    }

    fn review(&self, args: &[&str]) -> Review {
        let mut child = Command::new(env!("CARGO_BIN_EXE_folio"))
            .args(["review", "plan.md", "--no-window"])
            .args(args)
            .current_dir(self.dir())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        Review { child, lines }
    }

    fn run(&self, args: &[&str]) -> common::Run {
        folio(self.dir(), args, None)
    }

    fn poll(&self, since: Option<u64>, at: i64) -> Vec<Event> {
        Reader::wait(&self.file(), since).poll(at).unwrap()
    }
}

struct Review {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Review {
    fn next(&mut self) -> Value {
        json(&self.lines.next().unwrap().unwrap())
    }
}

impl Drop for Review {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn is(e: &Value, id: u64, event: &str) -> bool {
    e["id"] == id && e["event"] == event
}

#[test]
fn a_restore_event_names_the_block_its_version_now_and_the_entry() {
    let n = notes();
    n.revise("goal", "One.", 10);
    let entry = n.version("goal", "Keep every note in one place.");
    let done = n.restore("goal", "Keep every note in one place.", 20);
    let version = n.doc().block("goal").unwrap().content_version().to_string();
    let events = &n.wait(None.or(Some(0)))["events"];
    assert_eq!(
        events,
        &json!([{
            "id": 1, "event": "restore", "at": 20, "block": "goal", "action": "restore", "entry": entry,
            "block_text": "Keep every note in one place.", "version": version,
        }])
    );
    assert_eq!(done.events.len(), 1, "it is one event, not an edit beside it");
}

#[test]
fn an_undo_event_names_the_action_and_its_event() {
    let n = notes();
    let t = n.ask("goal", Some("one place"), 1);
    let s = n.suggest(&t, "one folder", 2);
    let accepted = n.accept(&s, 10).action.unwrap();
    let id = accepted.id;
    let e = n.undo(accepted, 11).unwrap().events.remove(0);
    let version = n.doc().block("goal").unwrap().content_version();
    assert_eq!(
        (e.event, e.action, e.undoes, e.block.as_deref(), e.version),
        (
            EventKind::Undo,
            Some(ActionKind::Accept),
            Some(id),
            Some("goal"),
            Some(version)
        )
    );
    assert_eq!((e.thread, e.suggestion), (Some(t.clone()), Some(s)));

    let closed = n.person(Kind::CloseThread { thread: t.clone() }, 12).action.unwrap();
    let id = closed.id;
    let e = n.undo(closed, 13).unwrap().events.remove(0);
    assert_eq!(
        (e.action, e.undoes, e.thread),
        (Some(ActionKind::Close), Some(id), Some(t))
    );

    n.revise("risks", "A lost disk.", 20);
    let back = n.restore("risks", "A full disk.", 21).action.unwrap();
    let (id, entry) = (back.id, back.version);
    let e = n.undo(back, 22).unwrap().events.remove(0);
    assert_eq!(
        (e.action, e.undoes, e.entry),
        (Some(ActionKind::Restore), Some(id), entry)
    );
}

#[test]
fn a_review_prints_the_choice_then_its_undo_as_it_happens() {
    let n = notes();
    let mut r = n.review(&["--resume", "0"]);
    let a = n.pick("store", 1, 10).action.unwrap();
    let e = r.next();
    assert!(is(&e, 1, "pick") && e["superseded"].is_null(), "{e}");
    assert_eq!(e["rewrite"], json!(["steps", "risks"]));
    n.undo(a, 11).unwrap();
    let e = r.next();
    assert!(is(&e, 2, "undo"), "{e}");
    assert_eq!(
        (&e["action"], &e["undoes"], &e["block"]),
        (&json!("pick"), &json!(1), &json!("store"))
    );
    assert_eq!(e["block_text"], "SQLite: one file");
    assert!(e["rewrite"].is_null(), "nobody rewrote anything for it: {e}");
}

#[test]
fn a_resumed_reader_gets_the_undo_as_the_current_choice_and_not_the_pick() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    n.undo(a, 11).unwrap();
    let ids = |v: &Value| -> Vec<(u64, Value)> {
        let all = v["events"].as_array().unwrap();
        all.iter()
            .map(|e| (e["id"].as_u64().unwrap(), e["again"].clone()))
            .collect()
    };
    let none = Value::Null;
    assert_eq!(ids(&n.wait(None)), [(2, none.clone())], "with no cursor");
    assert_eq!(ids(&n.wait(Some(2))), [(2, json!(true))], "after a restart");
    let mut r = n.review(&["--resume", "2"]);
    let e = r.next();
    assert!(is(&e, 2, "undo") && e["again"] == true, "{e}");
    // A cursor from before both gets both, and the first one says that it is void.
    let both = n.wait(Some(0));
    assert_eq!(ids(&both), [(1, none.clone()), (2, none)]);
    assert_eq!(both["events"][0]["superseded"], 2);
    assert!(both["events"][1]["superseded"].is_null());
    let log = std::fs::read_to_string(n.paths().events()).unwrap();
    assert!(!log.contains("superseded") && !log.contains("again"), "{log}");
}

#[test]
fn an_undone_choice_is_acknowledged_and_completed_as_any_other() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    n.revise("steps", "Make a folder.", 11);
    let undone = n.undo(a, 12).unwrap().events.remove(0);
    assert_eq!(undone.rewrite, ["steps"]);
    let id = undone.id.to_string();
    let r = n.run(&[
        "working",
        "plan.md",
        "--block",
        "store",
        "--event",
        &id,
        "--rewrite",
        "steps",
    ]);
    assert_eq!(r.code, 0, "{}", r.err);
    n.revise("steps", "Make a table.", 13);
    let r = n.run(&["working", "plan.md", "--block", "store", "--event", &id, "--complete"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(n.marked().is_empty());
    assert_eq!(
        n.wait(Some(undone.id))["events"],
        json!([]),
        "a finished one does not come again"
    );
}

#[test]
fn work_on_the_undone_choice_is_refused_with_the_event_that_took_its_place() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    n.working("store", 1, false, 11).unwrap();
    n.undo(a, 12).unwrap();
    let before = (n.text(), n.sidecars());
    for more in [&["--rewrite", "steps"][..], &["--complete"], &[]] {
        let args = [&["working", "plan.md", "--block", "store", "--event", "1"], more].concat();
        let r = n.run(&args);
        assert_eq!(r.code, 5, "{args:?}: {}", r.err);
        assert!(r.err.contains("event 2"), "{}", r.err);
    }
    // A text written for it does not get in either, whatever its base is.
    let v = n.doc().block("steps").unwrap().content_version().to_string();
    let args = ["revise", "plan.md", "steps", "--base", &v, "Make a folder."];
    let r = n.run(&[&args[..], &["--reason-decision", "store", "--reason-choice", "b"]].concat());
    assert_eq!(r.code, 5, "{}", r.err);
    assert_eq!((n.text(), n.sidecars()), before);
}

#[test]
fn a_text_made_on_the_words_before_a_restore_is_refused() {
    let n = notes();
    n.revise("steps", "One.", 10);
    let late = n.revision("steps", "Two.");
    n.restore("steps", "Write the reader.\n\nThen the writer.\n\nThen the tests.", 11);
    let before = n.text();
    let e = folio::host::apply(&n.file(), late, 12).unwrap_err();
    assert_eq!(e.exit_code(), 5, "{e}");
    assert_eq!(n.text(), before);
}

#[test]
fn ordinary_picks_come_as_before() {
    let n = notes();
    n.pick("store", 1, 10);
    n.pick("sync", 1, 11);
    let all = n.poll(None, 12);
    let kinds: Vec<_> = all.iter().map(|e| (e.id, e.event, e.again, e.superseded)).collect();
    assert_eq!(
        kinds,
        [(1, EventKind::Pick, false, None), (2, EventKind::Pick, false, None)]
    );
    let line = &n.wait(Some(0))["events"][0];
    let keys: Vec<_> = line.as_object().unwrap().keys().map(String::as_str).collect();
    let mut want = ["at", "block", "block_text", "event", "id", "rewrite", "text", "version"];
    want.sort_unstable();
    let mut keys = keys;
    keys.sort_unstable();
    assert_eq!(keys, want, "an ordinary pick has nothing new in it");
    // The newer choice of a decision takes the place of the older one.
    n.own("store", "On paper", 20);
    let ids = |all: Vec<Event>| all.into_iter().map(|e| e.id).collect::<Vec<_>>();
    assert_eq!(ids(n.poll(None, 21)), [2, 3]);
    assert_eq!(
        n.poll(Some(0), 21).iter().map(|e| e.superseded).collect::<Vec<_>>(),
        [Some(3), None, None]
    );
}

#[test]
fn a_pick_after_an_undo_is_the_current_one() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    n.undo(a, 11).unwrap();
    n.own("store", "On paper", 12);
    let now = n.poll(None, 13);
    assert_eq!(
        now.iter().map(|e| (e.id, e.event)).collect::<Vec<_>>(),
        [(3, EventKind::Pick)]
    );
    assert_eq!(n.working("store", 2, false, 14).unwrap_err().exit_code(), 5);
    n.working("store", 3, false, 14).unwrap();
}

#[test]
fn a_restored_answer_is_a_choice_to_take_and_a_restored_text_is_not() {
    let n = notes();
    n.pick("store", 1, 10);
    n.working("store", 1, true, 11).unwrap();
    n.revise("goal", "One.", 12);
    let store = n.restore("store", "Where do notes live? [a]", 20).events[0].id;
    let goal = n.restore("goal", "Keep every note in one place.", 21).events[0].id;
    let again: Vec<_> = n
        .poll(Some(goal), 500)
        .iter()
        .map(|e| (e.id, e.event, e.again))
        .collect();
    assert_eq!(again, [(store, EventKind::Restore, true)]);
    n.working("store", store, true, 501).unwrap();
    assert_eq!(n.working("goal", goal, true, 502).unwrap_err().exit_code(), 4);
    assert!(n.poll(Some(goal), 900).is_empty());
}

#[test]
fn the_undo_of_a_restore_is_the_last_word_on_the_decision() {
    let n = notes();
    n.pick("store", 1, 10);
    let back = n.restore("store", "Where do notes live? [a]", 11).action.unwrap();
    let undone = n.undo(back, 12).unwrap().events.remove(0);
    assert!(
        n.confirmed("store"),
        "the choice of before was confirmed on these words"
    );
    let now = n.poll(None, 13);
    assert_eq!(now.iter().map(|e| e.id).collect::<Vec<_>>(), [undone.id]);
    let because = Because {
        decision: Some(("store".into(), "b".into())),
        ..Because::default()
    };
    n.revise_for("steps", "Make a folder.", &because, 14).unwrap();
}

#[test]
fn a_reader_in_words_says_what_was_undone() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    n.undo(a, 11).unwrap();
    let r = n.run(&["wait", "plan.md", "--since", "0", "--timeout", "0"]);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(
        lines,
        [
            "1 pick store: Files: one per note (void since event 2)",
            "2 undo store: takes back pick, event 1",
            "cursor 2",
        ]
    );
    n.revise("goal", "One.", 12);
    n.restore("goal", "Keep every note in one place.", 13);
    let r = n.run(&["wait", "plan.md", "--since", "2", "--timeout", "0"]);
    assert!(r.out.contains("3 restore goal: version 4\n"), "{}", r.out);
}
