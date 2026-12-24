//! A document with an agent the person can call: a home of its own, fake programs that write
//! down how they were started, and a run kept in the test with the test's clock.
//!
//! The fakes are shell scripts. What one does is in `behaviour.sh` beside it; what it got is in
//! `rec/`, both outside of everything folio keeps. They answer with the real `folio`.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use folio::host::binding::{self, Access, Asked, Binding, Consent, Env, Kind, Place};
use folio::host::call::{Calls, Phase, RunRecord};
use folio::host::owner::Me;
use folio::host::runner::Runner;
use folio::host::status::{self, Status};
use folio::host::{self, DocFile, Home, picks};
use folio_core::{Kind as OpKind, MessageId, MessageKind, Op, ThreadId};
use folio_ui::{Call, CallError, Calling, Offer, Terms};

pub const CLAUDE: &str = "0f4c2a9e-1b7d-4c55-9a31-5d2f8e6b7c10";
pub const NEW: &str = "7be1d0c4-52aa-4f0e-8d6b-91c3a4e5f607";

/// When each test begins.
pub const T: i64 = 1_000_000;

pub const DOC: &str = "---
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

## Steps {#steps depends_on=store}

1. Make a table.
";

/// Writes down the call, then does what `behaviour.sh` says. `$n` counts the calls from 1.
const FAKE: &str = r#"#!/bin/sh
here=$(dirname "$0")
rec="$here/rec"
n=$(($(ls "$rec" | grep -c '^args\.') + 1))
for a in "$@"; do printf '%s\n' "$a"; done > "$rec/args.$n"
env > "$rec/env.$n"
pwd > "$rec/cwd.$n"
if [ -t 0 ] || [ -t 1 ] || [ -t 2 ]; then echo terminal > "$rec/terminal"; fi
. "$here/behaviour.sh"
"#;

/// What the fakes say of themselves, as the real programs do, and how they take the queue.
const COMMON: &str = r#"
conversation=__ID__
case "$*" in
  *--new*) conversation=__NEW__ ;;
  *--resume=*|*"exec resume"*|*--conversation=*) ;;
  *) conversation=__NEW__ ;;
esac
claude() {
  tools='"Read","Grep","Glob","Bash"'
  case "$*" in *Edit,Write*) tools="$tools,\"Edit\",\"Write\"" ;; esac
  echo '{"type":"system","subtype":"init","session_id":"'$conversation'","permissionMode":"dontAsk","mcp_servers":[],"tools":['$tools']}'
  cat > "$rec/request.$n"
}
codex() {
  echo '{"type":"thread.started","thread_id":"'$conversation'"}'
  cat > "$rec/request.$n"
}
other() {
  echo '{"folio_agent":1,"conversation":"'$conversation'","access":"'$1'"}'
  cat > "$rec/request.$n"
}
doc=$(cat "$here/document")
answer_all() {
  folio pending "$doc" | while read -r id rest; do
    case "$rest" in
      instruction*) folio working "$doc" --to "$id"; folio report "$doc" --to "$id" --activation 1 "Done by $n." ;;
      *) folio working "$doc" --to "$id"; folio answer "$doc" --to "$id" "Answer $n." ;;
    esac
  done
  folio wait "$doc" | while read -r event kind block rest; do
    if [ "$kind" = pick ]; then
      folio working "$doc" --block "${block%:}" --event "$event" --complete
    fi
  done
}
"#;

pub struct World {
    _tmp: tempfile::TempDir,
    pub root: PathBuf,
    pub file: DocFile,
    /// The agent's folder: the document is in it.
    pub work: PathBuf,
    pub env: Env,
    pub clock: Arc<AtomicI64>,
    /// The lock of the run the test keeps: dropping it is the end of the run's process.
    pub held: Arc<Mutex<Vec<(String, File)>>>,
}

pub fn world() -> World {
    named("plan.md")
}

/// The document is `name`.
pub fn named(name: &str) -> World {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let work = root.join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(root.join("home")).unwrap();
    let mut env = Env::new();
    env.insert("HOME".into(), root.join("home").into());
    env.insert("PATH".into(), std::env::var_os("PATH").unwrap());
    let file = Home::of(&env).unwrap().doc(&work.join(name)).unwrap();
    host::replace(&file, DOC).unwrap();
    World {
        _tmp: tmp,
        file,
        work,
        root,
        env,
        clock: Arc::new(AtomicI64::new(T)),
        held: Arc::default(),
    }
}

/// Text no other test looks for, in a script the test process never has open for writing: a
/// program started by another test at that moment would keep it busy.
fn program(path: &Path, text: &str) {
    let draft = path.with_extension("draft");
    std::fs::write(&draft, text).unwrap();
    let made = Command::new("/bin/sh")
        .args(["-c", "cat \"$1\" > \"$2\" && chmod 755 \"$2\"", "sh"])
        .args([&draft, path])
        .status();
    assert!(made.unwrap().success());
}

impl World {
    pub fn now(&self) -> i64 {
        self.clock.load(Ordering::SeqCst)
    }

    pub fn later(&self, seconds: i64) -> i64 {
        self.clock.fetch_add(seconds, Ordering::SeqCst) + seconds
    }

    pub fn home(&self) -> Home {
        Home::of(&self.env).unwrap()
    }

    pub fn place(&self) -> Place {
        self.home().place(&self.file).unwrap()
    }

    /// A fake program `name` that does `behaviour` (after the common words).
    pub fn fake(&self, name: &str, behaviour: &str) -> PathBuf {
        let dir = self.root.join("fakes").join(name);
        std::fs::create_dir_all(dir.join("rec")).unwrap();
        std::fs::write(dir.join("document"), self.file.to_str().unwrap()).unwrap();
        let path = dir.join(name);
        if !path.exists() {
            program(&path, FAKE);
        }
        self.behave(name, behaviour);
        path
    }

    pub fn behave(&self, name: &str, behaviour: &str) {
        let common = COMMON.replace("__ID__", CLAUDE).replace("__NEW__", NEW);
        let text = format!("{common}\n{behaviour}\n");
        std::fs::write(self.root.join("fakes").join(name).join("behaviour.sh"), text).unwrap();
    }

    /// What the fake wrote down: `args.1`, `env.1`, `request.1`, `cwd.1`.
    pub fn recorded(&self, name: &str, what: &str) -> String {
        let p = self.root.join("fakes").join(name).join("rec").join(what);
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    /// How often the fake was started.
    pub fn starts(&self, name: &str) -> usize {
        let rec = std::fs::read_dir(self.root.join("fakes").join(name).join("rec")).unwrap();
        rec.filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("args."))
            .count()
    }

    /// A pipe that lets a fake and the test wait for each other.
    pub fn pipe(&self, agent: &str, name: &str) -> PathBuf {
        let p = self.root.join("fakes").join(agent).join(name);
        assert!(Command::new("mkfifo").arg(&p).status().unwrap().success());
        p
    }

    pub fn asked(&self, agent: Kind, program: PathBuf) -> Asked {
        Asked {
            agent,
            name: (agent == Kind::Other).then(|| "Acme".to_string()),
            program: Some(program),
            directory: self.work.clone(),
            conversation: Some(CLAUDE.into()),
            access: Access::Edit,
            denied: vec![],
            pass_env: vec![],
        }
    }

    pub fn try_bind(&self, asked: &Asked) -> host::Result<Binding> {
        let b = binding::make(&self.file, asked, &self.env, self.now())?;
        binding::bind(&self.file, &b, &Me::default())?;
        Ok(b)
    }

    /// A document bound to a fake Claude Code that does `behaviour`.
    pub fn claude(&self, behaviour: &str) {
        let p = self.fake("claude", behaviour);
        self.try_bind(&self.asked(Kind::Claude, p)).unwrap();
    }

    pub fn binding(&self) -> Binding {
        let p = self.place();
        p.read(&p.binding()).unwrap().unwrap()
    }

    pub fn consent(&self) -> Option<Consent> {
        let p = self.place();
        p.read(&p.consent()).unwrap()
    }

    pub fn record(&self) -> Option<RunRecord> {
        let p = self.place();
        p.read(&p.run()).unwrap()
    }

    /// Calls whose runs the test keeps itself ([`World::runner`]).
    pub fn calls(&self) -> Calls {
        let (held, clock) = (self.held.clone(), self.clock.clone());
        self.real_calls()
            .with_clock(move || clock.load(Ordering::SeqCst))
            .with_spawn(Arc::new(move |_, id, lock| {
                held.lock().unwrap().push((id.to_string(), lock));
                Ok(())
            }))
    }

    /// Calls that start folio's own process.
    pub fn real_calls(&self) -> Calls {
        Calls::new(self.home(), self.env.clone(), env!("CARGO_BIN_EXE_folio").into())
    }

    pub fn calling(&self) -> Calling {
        self.calls().calling(&self.file)
    }

    pub fn terms(&self) -> Terms {
        match self.calling().offer {
            Offer::Ready { terms, .. } => terms,
            other => panic!("nothing to call: {other:?}"),
        }
    }

    /// The person calls on the conditions of now and allows them.
    pub fn call(&self) -> Result<(), CallError> {
        self.call_with(true, false)
    }

    pub fn call_with(&self, agrees: bool, new_conversation: bool) -> Result<(), CallError> {
        let call = Call {
            terms: self.terms(),
            agrees,
            new_conversation,
        };
        self.calls().call(&self.file, &call)
    }

    /// The keeper of the run that was called last.
    pub fn runner(&self) -> Runner {
        let id = self.held.lock().unwrap().last().expect("nothing was started").0.clone();
        Runner::new(self.calls(), &self.file, &id, self.now()).unwrap()
    }

    /// The person calls, and the run goes on until it is over with no time passing.
    pub fn run(&self) -> Phase {
        self.call().unwrap();
        self.to_end(&mut self.runner())
    }

    pub fn to_end(&self, r: &mut Runner) -> Phase {
        self.until(r, |r| !r.phase().lives())
    }

    /// The run goes on until `there`, at the time of the test's clock.
    pub fn until(&self, r: &mut Runner, there: impl Fn(&Runner) -> bool) -> Phase {
        for _ in 0..4_000 {
            r.poll(self.now()).unwrap();
            if there(r) {
                if !r.phase().lives() {
                    self.release();
                }
                return r.phase();
            }
            r.listen(Duration::from_millis(50));
        }
        panic!("the run stays {:?}", r.phase());
    }

    /// The end of the run's process. The lock is let go by name: a program that another test starts at
    /// this moment has a copy of the open file until its exec, and would keep it.
    pub fn release(&self) {
        for (_, lock) in self.held.lock().unwrap().drain(..) {
            lock.unlock().unwrap();
        }
    }

    /// The process of the run is gone without a word.
    pub fn crash(&self, r: Runner) {
        drop(r);
        self.release();
    }

    pub fn status(&self) -> Status {
        status::of(&self.file)
    }

    pub fn text(&self) -> String {
        std::fs::read_to_string(&self.file).unwrap()
    }

    pub fn ask(&self, text: &str) {
        self.person(question(text));
    }

    pub fn instruct(&self, text: &str) {
        let mut op = question(text);
        if let OpKind::Ask { kind, .. } = &mut op.kind {
            *kind = MessageKind::Instruction;
        }
        self.person(op);
    }

    pub fn pick(&self) -> u64 {
        let op = OpKind::Pick {
            block: "store".into(),
            option: 1,
            base: None,
        };
        self.person(Op::person(op))
    }

    /// The person's op; returns the id of its event.
    pub fn person(&self, op: Op) -> u64 {
        let a = host::apply(&self.file, op, self.now()).unwrap();
        a.events.first().map_or(0, |e| e.id)
    }

    pub fn done(&self) {
        self.person(Op::person(OpKind::Done { at: self.now() }));
    }

    /// `me` answers question `n`.
    pub fn answer(&self, me: &Me, n: u32, text: &str) -> host::Result<()> {
        let to = q(n);
        let op = Op::agent(OpKind::Answer {
            thread: to.thread.clone(),
            to: Some(to),
            text: text.into(),
        });
        host::apply_as(me, &self.file, op, self.now()).map(|_| ())
    }

    /// The texts of the agent under question `n`.
    pub fn answers(&self, n: u32) -> Vec<String> {
        let doc = host::read(&self.file).unwrap().doc;
        let t = doc.thread(&q(n).thread).unwrap();
        let mine = t.messages.iter().filter(|m| m.in_reply_to == Some(q(n)));
        mine.map(|m| m.text.clone()).collect()
    }

    /// Nothing waits for the agent.
    pub fn drained(&self) -> bool {
        let doc = host::read(&self.file).unwrap().doc;
        let log = host::events::of(&self.file);
        host::events::pending(&doc).is_empty() && picks::unfinished(&doc, &log, &self.status()).is_empty()
    }

    /// Every file folio wrote but the document: its own ones. Nothing is beside the document.
    pub fn persisted(&self) -> Vec<(PathBuf, String)> {
        assert!(!self.work.join(".folio").exists());
        let mut out = Vec::new();
        files(self.home().state(), &mut out);
        out
    }

    /// The records of the agent and its run among them.
    pub fn private(&self) -> Vec<(PathBuf, String)> {
        let mut all = self.persisted();
        all.retain(|(p, _)| p.starts_with(self.place().dir));
        all
    }
}

fn files(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    for f in std::fs::read_dir(dir).into_iter().flatten() {
        let p = f.unwrap().path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push((
                p.clone(),
                String::from_utf8_lossy(&std::fs::read(&p).unwrap()).into_owned(),
            ));
        }
    }
}

fn question(text: &str) -> Op {
    Op::person(OpKind::Ask {
        thread: None,
        block: "goal".into(),
        range: None,
        text: text.into(),
        kind: MessageKind::Question,
    })
}

/// The first message of thread `n`.
pub fn q(n: u32) -> MessageId {
    MessageId::new(ThreadId::from_number(n).unwrap(), 1)
}
