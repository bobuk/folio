//! Instructions of the person through the real command, each test on its own document in its
//! own folder: what `pending`, `wait` and `review` deliver (`delivery`), what `result` and Done
//! say (`outcome`), edits at the same time (`conflict`), and that the docs and the skill say
//! what the command does (`docs`).

mod common;
#[path = "instructions/conflict.rs"]
mod conflict;
#[path = "instructions/delivery.rs"]
mod delivery;
#[path = "instructions/docs.rs"]
mod docs;
#[path = "instructions/outcome.rs"]
mod outcome;

use std::io::{BufRead, BufReader, Lines};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Stdio};

use common::{Run, Sandbox, command, folio, sandbox};
use folio::host::Paths;
use folio::host::store::Service;
use serde_json::Value;

const DOC: &str = "---
folio: 1
title: Notes with no network
state: open
---

## Goal {#goal}

Notes open with no network.

## Steps {#steps}

1. Make a table.
";

/// A thread older than the kinds, at the end of a file.
const OLD: &str = "
q> {#t0001.1}
q> Why a table?
a> {#t0001.2 re=t0001.1}
a> To keep them.
q> {#t0001.3}
q> Then name it.
q> {#t0001.4}
q> And index it.
";

pub struct Doc {
    dir: Sandbox,
}

pub fn doc_of(text: &str) -> Doc {
    let dir = sandbox();
    std::fs::write(dir.path().join("plan.md"), text).unwrap();
    Doc { dir }
}

pub fn doc() -> Doc {
    doc_of(DOC)
}

pub fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_else(|e| panic!("{e}: {s}"))
}

/// A list of events or of what is pending: (id, event, message, activation, state, again).
pub fn rows(list: &Value) -> Vec<String> {
    let word = |v: &Value| v.as_str().unwrap_or("-").to_string();
    list.as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let n = e["activation"].as_u64().map_or("-".into(), |n| n.to_string());
            let again = if e["again"] == true { " again" } else { "" };
            let what = [&e["event"], &e["message"], &e["kind"]].map(word).join(" ");
            format!("{} {what} {n} {}{again}", e["id"], word(&e["state"]))
        })
        .collect()
}

impl Doc {
    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Where a service file of the document is, in a folder that is there.
    pub fn service(&self, file: Service) -> PathBuf {
        let path = Paths::of(&self.dir.doc("plan.md")).place(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        path
    }

    pub fn text(&self) -> String {
        std::fs::read_to_string(self.path("plan.md")).unwrap()
    }

    /// Saves the file as a plain editor does.
    pub fn save(&self, text: &str) {
        std::fs::write(self.path("plan.md"), text).unwrap();
    }

    /// `folio COMMAND plan.md ARGS…`.
    pub fn run(&self, command: &str, args: &[&str]) -> Run {
        let mut all = vec![command, "plan.md"];
        all.extend(args);
        folio(&self.dir.path(), &all, None)
    }

    pub fn ok(&self, command: &str, args: &[&str]) -> String {
        let r = self.run(command, args);
        assert_eq!(r.code, 0, "folio {command} {args:?}: {}", r.err);
        r.out
    }

    pub fn instruct(&self, text: &str) -> String {
        self.ok("ask", &["goal", "--quote", "no network", "--instruction", text])
    }

    pub fn report(&self, to: &str, activation: u32, text: &str) -> Run {
        self.run("report", &["--to", to, "--activation", &activation.to_string(), text])
    }

    pub fn pending(&self) -> Value {
        json(&self.ok("pending", &["--json"]))
    }

    /// `folio wait` that waits for nothing: the events, and the cursor.
    pub fn wait(&self, since: Option<u64>) -> (Vec<String>, u64) {
        let since = since.map(|c| c.to_string());
        let mut args = vec!["--timeout", "0", "--json"];
        if let Some(c) = &since {
            args.extend(["--since", c]);
        }
        let v = json(&self.ok("wait", &args));
        (rows(&v["events"]), v["cursor"].as_u64().unwrap())
    }

    pub fn result(&self) -> Value {
        json(&self.ok("result", &["--json"]))
    }

    pub fn review(&self, args: &[&str]) -> Review {
        let mut child = command(&self.dir.path())
            .args(["review", "plan.md", "--no-window", "--json"])
            .args(args)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        Review { child, lines }
    }
}

/// A running `folio review`: its lines come when it prints them, so a test waits for them.
pub struct Review {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Review {
    pub fn event(&mut self) -> Value {
        json(&self.lines.next().expect("the stream ended").unwrap())
    }

    pub fn row(&mut self) -> String {
        let e = self.event();
        rows(&Value::Array(vec![e])).remove(0)
    }

    /// The process is gone, as after a crash of the agent.
    pub fn kill(self) {
        drop(self);
    }

    pub fn finish(mut self) {
        assert!(self.lines.next().is_none());
        assert!(self.child.wait().unwrap().success());
    }
}

impl Drop for Review {
    /// A failed test leaves no process behind.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
