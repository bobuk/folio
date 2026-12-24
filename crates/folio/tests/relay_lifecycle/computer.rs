//! A computer with the real folio, and a service it goes to.

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

use blindrelay::device::{self, DeviceSession};
use blindrelay::server::{Limits, Relay as Service, spawn_local};
use folio::host::share::Share;
use folio::host::share::helper::{Helper, Link, Record};
use folio::host::share::overview::Overview;
use folio::host::{self, DocFile};
use folio_core::Kind;
use serde_json::Value;
use tokio::runtime::Runtime;

use crate::common::{Run, Sandbox, folio, sandbox};
use crate::relay_common::{LONG, PHONE, Phone, plan};

pub struct Computer {
    pub at: Sandbox,
    pub share: Share,
    pub threads: Runtime,
    /// Ends the helper when the whole test is killed: it waits for the end of its input, which
    /// comes with the end of this process.
    watcher: Child,
}

/// A helper never outlives its test, whatever broke.
impl Drop for Computer {
    fn drop(&mut self) {
        let _ = self.share.stop(host::now(), LONG);
        let _ = self.watcher.kill();
        let _ = self.watcher.wait();
    }
}

fn watcher(at: &Sandbox) -> Child {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "cat; exec \"$0\" share stop", env!("CARGO_BIN_EXE_folio")]);
    cmd.env("HOME", at.home_dir())
        .env_remove("XDG_STATE_HOME")
        .env_remove("FOLIO_RUN");
    // Whoever ends the tests ends their group.
    cmd.process_group(0).current_dir(at.path());
    cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd.spawn().unwrap()
}

pub fn computer() -> Computer {
    let at = sandbox();
    let folio = PathBuf::from(env!("CARGO_BIN_EXE_folio"));
    let share = Share::of(&at.home()).with_program(Some(folio));
    let threads = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build();
    Computer {
        watcher: watcher(&at),
        at,
        share,
        threads: threads.unwrap(),
    }
}

impl Computer {
    pub fn service(&self) -> (String, Arc<Service>) {
        self.threads.block_on(spawn_local(Limits::default())).unwrap()
    }

    pub fn run(&self, args: &[&str]) -> Run {
        folio(&self.at.path(), args, None)
    }

    /// `folio share ARGS…`, which must do it.
    pub fn ok(&self, args: &[&str]) -> String {
        let r = self.run(&[&["share"], args].concat());
        assert_eq!(r.code, 0, "folio share {args:?}: {}", r.err);
        r.out
    }

    pub fn file(&self, name: &str, word: &str) -> DocFile {
        std::fs::write(self.at.path().join(name), plan(word)).unwrap();
        self.at.doc(name)
    }

    /// Everything at once: a service, a shared document `a.md`, a helper with its line up.
    pub fn sharing(&self) -> (String, Arc<Service>, DocFile) {
        let (url, service) = self.service();
        let doc = self.file("a.md", "apple");
        self.ok(&["address", &url]);
        self.ok(&["on", "a.md"]);
        self.linked(Link::Connected);
        (url, service, doc)
    }

    pub fn record(&self) -> Option<Record> {
        match self.share.helper().unwrap() {
            Helper::Running(r) => Some(r),
            _ => None,
        }
    }

    pub fn linked(&self, link: Link) -> Record {
        let is = |h: &Helper| matches!(h, Helper::Running(r) if r.link == link);
        assert!(
            self.share.wait(LONG, is).unwrap(),
            "not {link:?}: {:?}",
            self.share.helper()
        );
        self.record().unwrap()
    }

    pub fn stopped(&self) {
        assert!(self.share.wait(LONG, |h| *h == Helper::Stopped).unwrap());
    }

    pub fn overview(&self) -> Overview {
        self.share.overview(host::now()).unwrap()
    }

    /// A device let in to `doc` with the code the command prints.
    pub fn phone(&self, doc: &str) -> Phone {
        let i: Value = serde_json::from_str(&self.ok(&["invite", doc, "--json"])).unwrap();
        let phone = Phone::new();
        let code = i["code"].as_str().unwrap();
        self.threads
            .block_on(device::pair("folio1", code, &phone.keys, PHONE.0, PHONE.1))
            .unwrap();
        phone
    }

    pub fn connect(&self, url: &str, phone: &Phone) -> blindrelay::Result<DeviceSession> {
        let keys = self.share.state().unwrap().keys().unwrap();
        self.threads.block_on(device::connect(url, &keys.public, &phone.keys))
    }

    pub fn get(&self, s: &DeviceSession, path: &str) -> (u16, Value) {
        let r = self.threads.block_on(s.request("GET", path, None)).unwrap();
        (r.status, r.body)
    }

    /// `phone` has no right any more: it gets a session, which tells it so and ends.
    pub fn hears_it_is_out(&self, url: &str, phone: &Phone) {
        let s = self
            .connect(url, phone)
            .expect("a device that was away hears that it is out");
        self.threads.block_on(async {
            let mut stream = s.subscribe(0).await.ok();
            // The refusal, or the end of the session when that came first.
            let list = s.request("GET", "/documents", None).await;
            assert!(list.is_err() || list.unwrap().status == 404);
            if let Some(stream) = &mut stream {
                assert_eq!(stream.recv().await, None, "the stream ends with the session");
            }
        });
        assert!(s.revoked());
    }
}

pub fn question(text: &str) -> Kind {
    Kind::Ask {
        thread: None,
        block: "goal".into(),
        range: None,
        text: text.into(),
        kind: Default::default(),
    }
}

/// The process is there.
pub fn lives(pid: u32) -> bool {
    let pid = rustix::process::Pid::from_raw(pid as i32).unwrap();
    rustix::process::test_kill_process(pid).is_ok()
}

pub fn kill(pid: u32) {
    let pid = rustix::process::Pid::from_raw(pid as i32).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::KILL).unwrap();
}
