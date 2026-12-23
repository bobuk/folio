//! The question queue (SPEC §5): `wait` returns at once with what is there, or wakes when
//! the person adds something; `review --no-window` streams events as JSON lines until Done
//! and ends with the result. No sleeps: each test waits on the child process or its output.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

mod common;
use common::folio;

const DOC: &str = "## Goal {#goal}\n\nKeep drafts next to the code.\n";

fn setup() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let r = folio(d.path(), &["new", "plan.md", "-"], Some(DOC));
    assert_eq!(r.code, 0, "{}", r.err);
    d
}

fn json(s: &str) -> serde_json::Value {
    serde_json::from_str(s).unwrap_or_else(|e| panic!("{e}: {s}"))
}

#[test]
fn wait_returns_pending_questions_at_once_with_a_cursor() {
    let d = setup();
    folio(d.path(), &["ask", "plan.md", "goal", "why?"], None);
    let r = folio(d.path(), &["wait", "plan.md", "--json"], None);
    let v = json(&r.out);
    assert_eq!(v["events"][0]["event"], "question");
    assert_eq!(v["events"][0]["message"], "t0001.1");
    assert_eq!(v["events"][0]["block_text"], "Keep drafts next to the code.");
    assert_eq!(v["cursor"], 1);
    let r = folio(
        d.path(),
        &["wait", "plan.md", "--since", "1", "--timeout", "0", "--json"],
        None,
    );
    assert_eq!(json(&r.out), serde_json::json!({"cursor": 1, "events": []}));
}

#[test]
fn a_question_typed_in_an_editor_is_an_event_too() {
    let d = setup();
    let file = d.path().join("plan.md");
    let text = std::fs::read_to_string(&file).unwrap() + "\nq> typed by hand\n";
    std::fs::write(&file, text).unwrap();
    let r = folio(d.path(), &["wait", "plan.md", "--json", "--timeout", "0"], None);
    let v = json(&r.out);
    assert_eq!(v["events"][0]["message"], "t0001.1", "{}", r.out);
    assert_eq!(v["events"][0]["text"], "typed by hand");
}

#[test]
fn wait_wakes_when_the_person_replies() {
    let d = setup();
    folio(d.path(), &["ask", "plan.md", "goal", "why?"], None);
    folio(d.path(), &["answer", "plan.md", "--to", "t0001.1", "because"], None);
    let child = Command::new(env!("CARGO_BIN_EXE_folio"))
        .args(["wait", "plan.md", "--since", "1", "--timeout", "60", "--json"])
        .current_dir(d.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let r = folio(d.path(), &["reply", "plan.md", "--to", "t0001", "and then?"], None);
    assert_eq!(r.code, 0, "{}", r.err);
    let out = child.wait_with_output().unwrap();
    let v = json(&String::from_utf8_lossy(&out.stdout));
    assert_eq!(v["events"][0]["event"], "reply");
    assert_eq!(v["events"][0]["message"], "t0001.3");
    assert_eq!(v["cursor"], 2);
    let status = std::fs::read_to_string(d.path().join(".folio/plan.status.json")).unwrap();
    let status = json(&status);
    assert!(status["watcher"]["at"].is_i64(), "wait leaves a heartbeat: {status}");
    assert_eq!(status["delivered"], 2, "the reply is out");
    let said = [&status["acked"], &status["working"], &status["picks"]];
    assert!(
        said.iter().all(|x| **x == serde_json::json!({})),
        "printing is no word of the agent: {status}"
    );
}

#[test]
fn review_streams_until_done_and_ends_with_the_result() {
    let d = setup();
    folio(d.path(), &["ask", "plan.md", "goal", "why?"], None);
    let mut child = Command::new(env!("CARGO_BIN_EXE_folio"))
        .args(["review", "plan.md", "--no-window", "--json"])
        .current_dir(d.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let first = json(&lines.next().unwrap().unwrap());
    assert_eq!(
        (first["event"].as_str(), first["id"].as_u64()),
        (Some("question"), Some(1))
    );
    folio(d.path(), &["answer", "plan.md", "--to", "t0001.1", "because"], None);
    let r = folio(d.path(), &["done", "plan.md"], None);
    assert_eq!(r.code, 0, "{}", r.err);
    let done = json(&lines.next().unwrap().unwrap());
    assert_eq!(done["event"], "done");
    let result = json(&lines.next().unwrap().unwrap());
    assert_eq!(result["event"], "result");
    assert_eq!(result["result"]["state"], "done");
    assert!(child.wait().unwrap().success());

    let resumed = folio(d.path(), &["review", "plan.md", "--resume", "1"], None);
    let last = resumed.out.lines().last().unwrap();
    assert_eq!(
        json(last)["event"],
        "result",
        "a resumed review after Done ends at once"
    );
}
