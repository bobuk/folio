//! A finished document in a folder of its own, and a `cm` and a `gh` in memory. They keep what
//! they were asked, make what they were told, and lose an answer where the test says so. Nothing
//! here reaches an account or a network.

#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use folio::host::DocFile;
use folio::host::tasks::Desk;
use folio::host::tasks::programs::{Broken, Commands, Output, Program};
use folio_core::tasks::{Approval, Destination, Edit, Preview, Refusal, TaskState};
use serde_json::{Value, json};

use crate::common::{Sandbox, sandbox};

/// When each test begins; [`World::clock`] moves it.
pub const T: i64 = 1_000_000;

pub const PLAN: &str = "---
folio: 1
title: Offline notes
state: done
done_at: 1000
---

## Goal {#goal}

Notes open with no network.

## Store {#store .decision by=agent}

Where do notes live?

- [x] a) SQLite {rec}
- [ ] b) Files
- own:

One store.

## Steps {#steps depends_on=store}

1. Make a table.
2. Read it first.

## Release {#release .steps depends_on=steps}

Ship it on Monday.
";

pub const TITLES: [&str; 3] = ["Make a table", "Read it first", "Release"];

/// What the next creation does.
#[derive(Clone, Copy, Debug)]
pub enum Act {
    Make,
    /// Makes nothing and ends with this error.
    Refuse(&'static str),
    /// Makes it; the answer is lost.
    Lose,
    /// Makes nothing; no answer either.
    Vanish,
    /// Makes it, prints it, and ends with this error.
    Complain(&'static str),
    /// Makes it and ends with an error that does not name it.
    Mumble,
}

type Hook = Arc<dyn Fn() + Send + Sync>;

pub struct State {
    pub missing: bool,
    pub cm_help: String,
    pub gh_help: String,
    pub projects: Value,
    /// What `gh repo view` says.
    pub repo: Value,
    /// The repository answers about `blockedBy`.
    pub blocked: bool,
    /// The lists do not come.
    pub blind: bool,
    pub issues: Vec<Value>,
    pub requests: Vec<Value>,
    pub calls: Vec<(Program, Vec<String>, String)>,
    pub next: VecDeque<Act>,
    /// Runs inside each creation, before it makes anything.
    pub hook: Option<Hook>,
}

pub struct Fake(Mutex<State>);

impl Fake {
    fn new() -> Arc<Fake> {
        Arc::new(Fake(Mutex::new(State {
            missing: false,
            cm_help: "--title <TITLE>\n--file <FILE>\n--json\n--after <ID>".into(),
            gh_help: "--title\n--body-file\n--blocked-by numbers".into(),
            projects: json!([{"id": 1, "slug": "notes", "name": "Notes"}, {"id": 2, "slug": "other"}]),
            repo: json!({"nameWithOwner": "acme/notes", "visibility": "PRIVATE", "hasIssuesEnabled": true}),
            blocked: true,
            blind: false,
            issues: Vec::new(),
            requests: Vec::new(),
            calls: Vec::new(),
            next: VecDeque::new(),
            hook: None,
        })))
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    /// The next creations end so, one after another.
    pub fn will(&self, acts: &[Act]) {
        self.state().next.extend(acts);
    }

    /// The creations that were asked for: arguments and stdin.
    pub fn sent(&self) -> Vec<(Vec<String>, String)> {
        let s = self.state();
        let new = |a: &[String]| (a[1] == "new" || a[1] == "create") && !a.contains(&"--help".to_string());
        let all = s.calls.iter().filter(|(_, a, _)| new(a));
        all.map(|(_, a, i)| (a.clone(), i.clone())).collect()
    }
}

fn ok(out: impl ToString) -> Result<Output, Broken> {
    Ok(Output {
        code: 0,
        out: out.to_string(),
        err: String::new(),
    })
}

fn bad(err: &str) -> Result<Output, Broken> {
    Ok(Output {
        code: 1,
        out: String::new(),
        err: err.into(),
    })
}

/// The value of `--name=VALUE`.
fn given(args: &[String], name: &str) -> Vec<String> {
    let start = format!("--{name}=");
    args.iter()
        .filter_map(|a| a.strip_prefix(&start))
        .map(str::to_owned)
        .collect()
}

impl State {
    fn make(&mut self, program: Program, args: &[String], input: &str) -> Result<Output, Broken> {
        let act = self.next.pop_front().unwrap_or(Act::Make);
        match act {
            Act::Refuse(why) => return bad(why),
            Act::Vanish => return Err(Broken::Cut("no answer in 60 s".into())),
            _ => {}
        }
        let title = given(args, "title").remove(0);
        let printed = match program {
            Program::Cm => {
                let id = 40 + self.requests.len();
                let after = given(args, "after");
                let r = json!({"id": id, "code": format!("notes#{id}"), "title": title, "text": input, "after": after});
                self.requests.push(r.clone());
                r.to_string()
            }
            Program::Gh => {
                let n = 7 + self.issues.len();
                let url = format!("https://github.com/acme/notes/issues/{n}");
                let at = jiff::Timestamp::from_second(T).unwrap().to_string();
                let blocked = given(args, "blocked-by");
                self.issues.push(json!({
                    "number": n, "url": url, "title": title, "body": input, "createdAt": at, "blockedBy": blocked,
                }));
                format!("{url}\n")
            }
        };
        match act {
            Act::Lose => Err(Broken::Cut("no answer in 60 s".into())),
            Act::Mumble => bad("connection reset"),
            Act::Complain(why) => Ok(Output {
                code: 1,
                out: printed,
                err: why.into(),
            }),
            _ => ok(printed),
        }
    }
}

impl Commands for Fake {
    fn run(&self, program: Program, args: &[String], input: &str) -> Result<Output, Broken> {
        let all: Vec<&str> = args.iter().map(String::as_str).collect();
        let hook = {
            let mut s = self.state();
            if s.missing {
                return Err(Broken::Missing);
            }
            s.calls.push((program, args.to_vec(), input.to_owned()));
            match (program, &all[..]) {
                (Program::Cm, ["request", "new", "--help"]) => return ok(&s.cm_help),
                (Program::Gh, ["issue", "create", "--help"]) => return ok(&s.gh_help),
                (Program::Cm, ["project", "list", ..]) => return ok(&s.projects),
                (Program::Gh, ["repo", "view", ..]) => {
                    return match s.repo.as_str() {
                        Some(why) => bad(why),
                        None => ok(&s.repo),
                    };
                }
                (Program::Cm, ["request", "list", ..]) | (Program::Gh, ["issue", "list", ..]) => {
                    if all.contains(&"number,blockedBy") && !s.blocked {
                        return bad("Field 'blockedBy' doesn't exist on type 'Issue'");
                    }
                    if s.blind && !all.contains(&"number,blockedBy") {
                        return bad("no network");
                    }
                    let list = match program {
                        Program::Cm => &s.requests,
                        Program::Gh => &s.issues,
                    };
                    return ok(Value::from(list.clone()));
                }
                (_, ["request", "new", ..] | ["issue", "create", ..]) => {}
                other => panic!("nobody expects {other:?}"),
            }
            s.hook.clone()
        };
        if let Some(h) = hook {
            h();
        }
        self.state().make(program, args, input)
    }
}

pub struct World {
    computer: Sandbox,
    dir: PathBuf,
    pub fake: Arc<Fake>,
    pub clock: Arc<AtomicI64>,
}

pub fn world() -> World {
    with(PLAN)
}

pub fn with(plan: &str) -> World {
    let computer = sandbox();
    let dir = computer.path();
    std::fs::write(dir.join("plan.md"), plan).unwrap();
    World {
        computer,
        dir,
        fake: Fake::new(),
        clock: Arc::new(AtomicI64::new(T)),
    }
}

pub fn cm() -> Destination {
    Destination::Cm {
        project: "notes".into(),
    }
}

pub fn issues() -> Destination {
    Destination::GitHub {
        repository: "acme/notes".into(),
    }
}

pub fn todo() -> Destination {
    Destination::Markdown { file: "TODO.md".into() }
}

impl World {
    pub fn path(&self) -> &Path {
        &self.dir
    }

    pub fn file(&self) -> DocFile {
        self.computer.doc("plan.md")
    }

    /// What folio keeps for the tasks.
    pub fn record(&self) -> PathBuf {
        self.file().state().join("tasks.json")
    }

    pub fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.path().join(name)).unwrap_or_default()
    }

    /// The desk of a window, as if folio had just been started.
    pub fn desk(&self) -> Desk {
        let clock = self.clock.clone();
        Desk::new(&self.file(), self.fake.clone()).with_clock(move || clock.load(Ordering::SeqCst))
    }

    pub fn later(&self, seconds: i64) {
        self.clock.fetch_add(seconds, Ordering::SeqCst);
    }

    /// A desk whose destination is chosen and looked at.
    pub fn at(&self, to: &Destination) -> Desk {
        let d = self.desk();
        d.choose(to).unwrap();
        d.check().unwrap();
        d
    }
}

/// The press on the button, on the words as the person sees them now.
pub fn press(d: &Desk) -> Result<(), Refusal> {
    d.create(&approve(&d.preview().unwrap(), false))
}

pub fn approve(p: &Preview, publish: bool) -> Approval {
    Approval {
        destination: p.destination.clone().unwrap(),
        words: p.words,
        publish,
    }
}

pub fn state(d: &Desk, title: &str) -> TaskState {
    let p = d.preview().unwrap();
    let all = format!("{:?}", p.tasks.iter().map(|t| &t.task.title).collect::<Vec<_>>());
    let t = p.tasks.into_iter().find(|t| t.task.title == title);
    t.unwrap_or_else(|| panic!("no «{title}» in {all}")).state
}

/// `created #7`, `failed`, `blocked`…: a word for each task, in order.
pub fn states(d: &Desk) -> Vec<String> {
    let one = |s: &TaskState| match s {
        TaskState::New => "new".into(),
        TaskState::Blocked { .. } => "blocked".into(),
        TaskState::Sending => "sending".into(),
        TaskState::Created { made, .. } => format!("created {}", made.name),
        TaskState::Failed { .. } => "failed".into(),
        TaskState::Unresolved { .. } => "unresolved".into(),
    };
    d.preview().unwrap().tasks.iter().map(|t| one(&t.state)).collect()
}

pub fn retitle(d: &Desk, from: &str, to: &str) {
    let p = d.preview().unwrap();
    let t = &p.tasks.iter().find(|t| t.task.title == from).unwrap().task;
    d.edit(&Edit::Words {
        task: t.id.clone(),
        base: t.version,
        title: to.into(),
        description: t.description.clone(),
    })
    .unwrap();
}
