//! A folio of an older version for the tests: a process named `folio-old` with the document
//! in its arguments, as `folio open plan.md` or `folio review plan.md` has it. It knows only
//! `<file>.lock` and `.folio/<stem>.*`, takes the lock for one write at a time, and does what
//! the test tells it, line by line: between two lines it stands still with no lock.

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use folio::host::store::{append, write_atomic};
use folio::host::{POLICY, events};
use folio_core::markdown::parse;
use folio_core::{Kind, Op, apply};
use serde_json::{Value, json};

/// The files of 0.1.0 next to a document.
pub struct Files {
    file: PathBuf,
}

impl Files {
    pub fn of(file: &Path) -> Files {
        let file = file.to_path_buf();
        Files { file }
    }

    pub fn lock(&self) -> PathBuf {
        PathBuf::from(format!("{}.lock", self.file.display()))
    }

    pub fn at(&self, name: &str) -> PathBuf {
        if name == "unfinished.json" {
            // Of a build after 0.1.0, by the whole name.
            let file = self.file.file_name().unwrap().to_str().unwrap();
            return self.file.with_file_name(".folio").join(format!("{file}.{name}"));
        }
        let stem = self.file.file_stem().unwrap().to_str().unwrap();
        self.file.with_file_name(".folio").join(format!("{stem}.{name}"))
    }

    /// One write as 0.1.0 made it: the lock, the document, its base, the event.
    pub fn write(&self, op: Op, at: i64) -> Vec<u64> {
        let lock = self.take();
        let src = std::fs::read_to_string(&self.file).unwrap();
        let (disk, by) = (parse(&src), op.by);
        let after = apply(&disk.doc, op, &POLICY).unwrap().document;
        let out = disk.write(&after).unwrap();
        write_atomic(&self.file, &out).unwrap();
        write_atomic(&self.at("base"), &out).unwrap();
        let found = events::of_change(&disk.doc, &parse(&out).doc, by, at);
        let first = events::read(&self.at("events")).last().map_or(1, |e| e.id + 1);
        let mut ids = Vec::new();
        let lines: Vec<String> = (first..)
            .zip(found)
            .map(|(id, mut e)| {
                e.id = id;
                ids.push(id);
                serde_json::to_string(&e).unwrap()
            })
            .collect();
        append(&self.at("events"), &lines).unwrap();
        drop(lock);
        ids
    }

    /// A reader's look at `at`: its heartbeat, and the events after `cursor`.
    fn poll(&self, cursor: u64, at: i64) -> Vec<u64> {
        let lock = self.take();
        let status = std::fs::read_to_string(self.at("status.json")).unwrap_or_else(|_| "{}".into());
        let mut status: Value = serde_json::from_str(&status).unwrap();
        status["watcher"] = json!({"since": at, "at": at, "stopped": false});
        write_atomic(&self.at("status.json"), status.to_string()).unwrap();
        drop(lock);
        let log = events::read(&self.at("events"));
        log.iter().map(|e| e.id).filter(|id| *id > cursor).collect()
    }

    fn take(&self) -> std::fs::File {
        let mut o = OpenOptions::new();
        let f = o.create(true).truncate(false).write(true).open(self.lock()).unwrap();
        f.lock().unwrap();
        f
    }
}

pub fn ask(block: &str, text: &str) -> Op {
    Op::person(Kind::Ask {
        thread: None,
        block: block.into(),
        range: None,
        text: text.into(),
        kind: Default::default(),
    })
}

/// A running old folio; it ends when it is dropped.
pub struct Old {
    child: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
}

impl Old {
    /// Starts it on `file`; it stands still from the first moment.
    pub fn start(file: &Path) -> Old {
        // The program's name is what a list of processes shows.
        let name = file.with_file_name("../folio-old");
        if !name.exists() {
            std::os::unix::fs::symlink(std::env::current_exe().unwrap(), &name).unwrap();
        }
        let mut child = Command::new(name)
            .args(["--ignored", "--exact", "old::an_old_folio", "--nocapture"])
            .arg(file)
            .env("FOLIO_OLD_FILE", file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let to = child.stdin.take();
        let from = BufReader::new(child.stdout.take().unwrap());
        let mut old = Old { child, to, from };
        old.say(json!(["hello"]));
        old
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// The person asks in the old window.
    pub fn ask(&mut self, block: &str, text: &str, at: i64) -> Vec<u64> {
        self.say(json!(["ask", block, text, at]))
    }

    /// The old reader looks.
    pub fn poll(&mut self, cursor: u64, at: i64) -> Vec<u64> {
        self.say(json!(["poll", cursor, at]))
    }

    /// Sends a line and waits until it is done.
    fn say(&mut self, what: Value) -> Vec<u64> {
        writeln!(self.to.as_ref().unwrap(), "{what}").unwrap();
        loop {
            let mut line = String::new();
            assert!(self.from.read_line(&mut line).unwrap() > 0, "the old folio ended");
            if let Some((_, reply)) = line.split_once("@old ") {
                return serde_json::from_str(reply).unwrap();
            }
        }
    }

    pub fn end(self) {}
}

impl Drop for Old {
    fn drop(&mut self) {
        // The end of its input ends it.
        self.to.take();
        let _ = self.child.wait();
    }
}

#[test]
#[ignore = "the old folio of the other tests, not a test"]
fn an_old_folio() {
    let Some(file) = std::env::var_os("FOLIO_OLD_FILE") else {
        return;
    };
    let files = Files::of(Path::new(&file));
    for line in std::io::stdin().lines() {
        let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let text = |i: usize| v[i].as_str().unwrap();
        let ids = match text(0) {
            "ask" => files.write(ask(text(1), text(2)), v[3].as_i64().unwrap()),
            "poll" => files.poll(v[1].as_u64().unwrap(), v[2].as_i64().unwrap()),
            _ => Vec::new(),
        };
        println!("\n@old {}", json!(ids));
    }
}
