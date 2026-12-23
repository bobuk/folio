//! The same rules through the real command: what an agent with a shell sees.

use std::io::{BufRead, BufReader, Lines};
use std::process::{Child, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

use super::*;
use crate::common::{Run, folio};

impl Doc {
    fn run(&self, args: &str) -> Run {
        folio(self.dir(), &args.split(' ').collect::<Vec<_>>(), None)
    }

    fn ok(&self, args: &str) -> String {
        let r = self.run(args);
        assert_eq!(r.code, 0, "folio {args}: {}", r.err);
        r.out
    }

    fn review(&self, args: &[&str]) -> (Child, Lines<BufReader<ChildStdout>>) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_folio"))
            .args(["review", "plan.md", "--no-window", "--json"])
            .args(args)
            .current_dir(self.dir())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        (child, lines)
    }
}

fn read(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_else(|e| panic!("{e}: {s}"))
}

fn next(lines: &mut Lines<BufReader<ChildStdout>>) -> Value {
    read(&lines.next().expect("the stream ended").unwrap())
}

#[test]
fn an_agent_takes_a_choice_from_the_event_to_done() {
    let d = doc();
    let (mut child, mut events) = d.review(&[]);
    d.ok("pick plan.md store b --as person");
    let e = next(&mut events);
    assert_eq!(
        (&e["event"], &e["id"], &e["block"]),
        (&json!("pick"), &json!(1), &json!("store"))
    );
    assert_eq!(
        (&e["rewrite"], &e["text"]),
        (&json!(["steps", "risks"]), &json!("Files"))
    );
    d.ok("working plan.md --block store --event 1");
    d.ok("working plan.md --block store --event 1 --rewrite steps --rewrite risks --note folders");
    assert_eq!(d.run("done plan.md").code, 4);
    let v = d.version("steps").to_string();
    d.ok(&format!("revise plan.md steps --base {v} Folders."));
    d.ok("working plan.md --block store --event 1 --complete");
    d.ok("done plan.md");
    assert_eq!(next(&mut events)["event"], "done");
    let result = next(&mut events);
    assert_eq!(result["result"]["decisions"][0]["answer"], "Files");
    assert!(child.wait().unwrap().success());
    let text = d.text();
    for word in ["rewrite", "folders", "acked", "watcher", "again"] {
        assert!(!text.contains(word), "`{word}` went into the document:\n{text}");
    }
}

#[test]
fn the_command_refuses_a_wrong_call_with_its_exit_code() {
    let d = doc();
    d.ok("pick plan.md store b --as person");
    d.ok("pick plan.md store --own Paper");
    for (args, code) in [
        ("working plan.md", 2),
        ("working plan.md --block store", 2),
        ("working plan.md --event 2", 2),
        ("working plan.md --to t0001.1 --block store --event 2", 2),
        ("working plan.md --to t0001.1 --complete", 2),
        ("working plan.md --block store --event 2 --complete --rewrite steps", 2),
        ("working plan.md --to t0001.1", 3),
        ("working plan.md --block store --event 9", 3),
        ("working plan.md --block sync --event 2", 4),
        ("working plan.md --block store --event 2 --rewrite goal", 4),
        ("working plan.md --block store --event 1", 5),
    ] {
        let r = d.run(args);
        assert_eq!(r.code, code, "folio {args}: {}", r.err);
    }
    assert!(d.status().picks.is_empty());
}

#[test]
fn a_restarted_review_and_a_wait_give_the_choice_printed_before_the_cursor() {
    let d = doc();
    d.ok("pick plan.md store b --as person");
    let got = read(&d.ok("wait plan.md --json --timeout 0"));
    assert_eq!(
        (&got["cursor"], got["events"].as_array().unwrap().len()),
        (&json!(1), 1)
    );
    let got = read(&d.ok("wait plan.md --since 1 --json --timeout 0"));
    assert_eq!(
        (&got["events"][0]["id"], &got["events"][0]["again"]),
        (&json!(1), &json!(true))
    );
    assert_eq!(got["cursor"], 1);

    let (mut child, mut events) = d.review(&["--resume", "1"]);
    let e = next(&mut events);
    assert_eq!((&e["id"], &e["again"]), (&json!(1), &json!(true)));
    d.ok("working plan.md --block store --event 1 --complete");
    d.ok("pick plan.md sync b --as person");
    let e = next(&mut events);
    assert_eq!(
        (&e["id"], &e["again"]),
        (&json!(2), &Value::Null),
        "nothing came between"
    );
    d.ok("working plan.md --block sync --event 2 --complete");
    let got = read(&d.ok("wait plan.md --since 2 --json --timeout 0"));
    assert_eq!(got, json!({"cursor": 2, "events": []}));
    d.ok("done plan.md");
    assert_eq!(next(&mut events)["event"], "done");
    assert!(child.wait().unwrap().success());
    let log = std::fs::read_to_string(Paths::of(&d.file).events()).unwrap();
    assert!(!log.contains("again"), "a repeat is not logged: {log}");
}

/// Claude Code's Monitor ends its command with a signal.
#[cfg(unix)]
#[test]
fn a_review_asked_to_end_says_that_nobody_watches() {
    let d = doc();
    d.ok("pick plan.md store b --as person");
    let (mut child, mut events) = d.review(&[]);
    next(&mut events);
    assert!(!d.status().watcher.unwrap().stopped);
    let sent = Command::new("kill").arg(child.id().to_string()).status().unwrap();
    assert!(sent.success());
    assert!(child.wait().unwrap().success());
    assert!(d.status().watcher.unwrap().stopped);
    let (mut child, mut events) = d.review(&["--resume", "1"]);
    next(&mut events);
    assert!(!d.status().watcher.unwrap().stopped, "a new review watches again");
    // Its reader goes: the next event has nowhere to go, and is not delivered.
    drop(events);
    d.ok("pick plan.md sync b --as person");
    assert!(child.wait().unwrap().success());
    let s = d.status();
    assert_eq!((s.watcher.unwrap().stopped, s.delivered), (true, Some(1)));
}

#[test]
fn the_result_follows_an_own_answer_and_the_way_back() {
    let d = doc();
    let answer = |args: &str, choice: Value, words: &str| {
        d.ok(args);
        let r = read(&d.ok("result plan.md --json"));
        let got = &r["decisions"][0];
        assert_eq!((&got["choice"], &got["answer"]), (&choice, &json!(words)), "{args}");
        let store = d.text().split("## Sync").next().unwrap().to_string();
        assert_eq!(store.matches("[x]").count(), 1, "{store}");
        assert!(store.contains("a) SQLite {rec}"), "{store}");
        assert_eq!(d.run("check plan.md").code, 0);
    };
    let option = |i: usize, label: &str| json!({"kind": "option", "index": i, "label": label});
    answer("pick plan.md store --own Paper", json!({"kind": "own"}), "Paper");
    answer("pick plan.md store a --as person", option(0, "a"), "SQLite");
    answer("pick plan.md store --own Mail", json!({"kind": "own"}), "Mail");
    answer("pick plan.md store b --as person", option(1, "b"), "Files");

    // A file of folio 0.1.0 with two marks.
    host::replace(&d.file, &DOC.replacen("- own:", "- [x] own: Paper", 1)).unwrap();
    assert_eq!(d.run("check plan.md").code, 0);
    let first = |s: String| s.lines().find(|l| l.starts_with("decision store")).unwrap().to_string();
    assert_eq!(first(d.ok("result plan.md")), "decision store own: Paper");
    answer("pick plan.md store a --as person", option(0, "a"), "SQLite");
}
