//! A computer with shared documents and the devices that call it. The clock is the test's; the
//! helper is a task of the test unless it is about the process.
#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use blindrelay::daemon::Handler;
use blindrelay::device::{self, DeviceSession};
use blindrelay::devices::{DeviceInfo, DeviceStore, NewDevice};
use blindrelay::envelope::ApiRequest;
use blindrelay::keys::{KeyPair, device_id};
use blindrelay::pairing::PairingCode;
use blindrelay::server::{Limits, Relay as Service, spawn_local};
use folio::host::DocFile;
use folio::host::share::helper::{Duty, Helper, Link};
use folio::host::share::{Invitation, PREFIX, Share};
use folio::relay::{Relay, Watch, helper};
use serde_json::{Value, json};
use tokio::runtime::Runtime;

use crate::common::{Sandbox, sandbox};

/// When the tests begin.
pub const NOW: i64 = 1_800_000_000;
/// How long a test waits for another process or task before it fails.
pub const LONG: Duration = Duration::from_secs(20);

/// One rule with the function that breaks when folio does.
pub type Case = (&'static str, fn());

/// Runs every case at once, says which ran, and fails with the names of those that broke.
pub fn cases(all: &[Case]) {
    let broken: Vec<&str> = std::thread::scope(|s| {
        let run = all.iter().map(|(name, f)| (*name, s.spawn(f))).collect::<Vec<_>>();
        run.into_iter()
            .filter_map(|(n, t)| t.join().is_err().then_some(n))
            .collect()
    });
    for (name, _) in all {
        let how = if broken.contains(name) { "FAILED" } else { "ok" };
        println!("case {name}: {how}");
    }
    println!("{} cases", all.len());
    assert!(!all.is_empty() && broken.is_empty(), "broken: {broken:?}");
}

/// A plan with a text, two decisions and a block that depends on one; `word` is in its title and
/// its text and nowhere else.
pub fn plan(word: &str) -> String {
    format!(
        "---
folio: 1
title: Plan {word}
---

## Goal {{#goal}}

Keep every {word} in one place.

## Store {{#store .decision by=agent}}

Where do notes live?

- [ ] a) SQLite: one file {{rec}}
- [ ] b) Files: one per note
- own:

Copying is easy.

## Steps {{#steps depends_on=store}}

Write the reader.

Then the writer.
"
    )
}

pub struct Desk {
    pub computer: Sandbox,
    pub share: Share,
    pub relay: Relay,
    clock: Arc<AtomicI64>,
    threads: Runtime,
}

/// A computer whose service is an address nobody is at.
pub fn desk() -> Desk {
    desk_watched(Arc::new(|_| Ok(())))
}

pub fn desk_watched(watch: Watch) -> Desk {
    let computer = sandbox();
    let share = Share::of(&computer.home()).with_program(None);
    let clock = Arc::new(AtomicI64::new(NOW));
    let time = clock.clone();
    let relay = Relay::with(share.clone(), Arc::new(move || time.load(Ordering::SeqCst)), watch);
    let threads = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build();
    share.set_address("ws://127.0.0.1:9", NOW).unwrap();
    Desk {
        computer,
        share,
        relay,
        clock,
        threads: threads.unwrap(),
    }
}

impl Desk {
    pub fn now(&self) -> i64 {
        self.clock.load(Ordering::SeqCst)
    }

    pub fn set_clock(&self, at: i64) {
        self.clock.store(at, Ordering::SeqCst);
    }

    pub fn block_on<T>(&self, f: impl Future<Output = T>) -> T {
        self.threads.block_on(f)
    }

    /// The same computer after folio began again: nothing in memory is left.
    pub fn again(&self) -> Relay {
        let time = self.clock.clone();
        let clock = Arc::new(move || time.load(Ordering::SeqCst));
        Relay::with(self.share.clone(), clock, Arc::new(|_| Ok(())))
    }

    /// A new document, not shared.
    pub fn file(&self, name: &str, word: &str) -> DocFile {
        std::fs::write(self.computer.path().join(name), plan(word)).unwrap();
        self.computer.doc(name)
    }

    /// A new shared document with its id for devices.
    pub fn shared(&self, name: &str, word: &str) -> (DocFile, String) {
        let doc = self.file(name, word);
        let id = self.share.enable(&doc, self.now()).unwrap().id;
        (doc, id)
    }

    /// A new device that may open `doc`.
    pub fn device(&self, doc: &DocFile) -> Phone {
        let phone = Phone::new();
        assert!(self.pair(&phone, &self.share.invite(doc, self.now()).unwrap()));
        phone
    }

    /// Pairs as the library does once it has proved the device's key; false when it is refused.
    pub fn pair(&self, phone: &Phone, i: &Invitation) -> bool {
        let code = PairingCode::parse(PREFIX, &i.code).unwrap();
        assert_eq!(code.offer_id(), i.id);
        let Some(secret) = self.relay.take_offer(&i.id, 0) else {
            return false;
        };
        assert_eq!(secret, code.secret);
        !self.relay.add(phone.asks(&i.id)).revoked
    }

    pub fn call(&self, phone: &Phone, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        self.call_to(&self.relay, phone, method, path, body)
    }

    pub fn call_to(&self, r: &Relay, phone: &Phone, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let req = ApiRequest {
            method: method.into(),
            path: path.into(),
            body,
        };
        let r = self.block_on(r.request(phone.info(), req));
        (r.status, r.body)
    }

    pub fn get(&self, phone: &Phone, path: &str) -> (u16, Value) {
        self.call(phone, "GET", path, None)
    }

    pub fn act(&self, phone: &Phone, doc: &str, action: &str, op: Value) -> (u16, Value) {
        self.act_on(&self.relay, phone, doc, action, op)
    }

    pub fn act_on(&self, r: &Relay, phone: &Phone, doc: &str, action: &str, op: Value) -> (u16, Value) {
        let body = json!({ "action": action, "op": op });
        self.call_to(r, phone, "POST", &format!("/documents/{doc}/actions"), Some(body))
    }

    /// The version of a block, as a device reads it.
    pub fn version(&self, phone: &Phone, doc: &str, block: &str) -> Value {
        let (status, body) = self.get(phone, &format!("/documents/{doc}"));
        assert_eq!(status, 200, "{body}");
        body["versions"][block].clone()
    }

    /// Starts a service and the helper as a task, and waits until they are connected.
    pub fn online(&self) -> Online {
        let (url, service) = self.block_on(spawn_local(Limits::default())).unwrap();
        let task = self.online_at(&url);
        Online { url, service, task }
    }

    /// The same with a service that runs already.
    pub fn online_at(&self, url: &str) -> tokio::task::JoinHandle<folio::host::Result<()>> {
        self.share.set_address(url, self.now()).unwrap();
        let duty = Duty::taken(&self.share).unwrap();
        let task = self.threads.spawn(helper::serve(self.relay.clone(), duty));
        self.linked(Link::Connected);
        task
    }

    /// Waits until the helper says so of its connection.
    pub fn linked(&self, link: Link) {
        let is = |h: &Helper| matches!(h, Helper::Running(r) if r.link == link);
        assert!(self.share.wait(LONG, is).unwrap(), "{:?}", self.share.helper());
    }

    /// Waits until the helper has followed everything written so far.
    pub fn followed(&self) {
        let now = self.share.state().unwrap().generation;
        assert!(self.share.followed(now, LONG).unwrap());
    }

    pub fn connect(&self, on: &Online, phone: &Phone) -> blindrelay::Result<DeviceSession> {
        let keys = self.share.state().unwrap().keys().unwrap();
        self.block_on(device::connect(&on.url, &keys.public, &phone.keys))
    }
}

pub struct Online {
    pub url: String,
    pub service: Arc<Service>,
    pub task: tokio::task::JoinHandle<folio::host::Result<()>>,
}

/// A device. Every one says the same name of itself.
#[derive(Clone)]
pub struct Phone {
    pub keys: KeyPair,
}

pub const PHONE: (&str, &str) = ("My phone", "phone");

impl Phone {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Phone {
        Phone {
            keys: KeyPair::generate(),
        }
    }

    pub fn id(&self) -> String {
        device_id(&self.keys.public)
    }

    pub fn asks(&self, offer: &str) -> NewDevice {
        NewDevice {
            key: self.keys.public,
            name: PHONE.0.into(),
            kind: PHONE.1.into(),
            offer: offer.into(),
        }
    }

    /// As the library names it in every call of its session.
    pub fn info(&self) -> DeviceInfo {
        DeviceInfo {
            id: self.id(),
            key: self.keys.public,
            name: PHONE.0.into(),
            kind: PHONE.1.into(),
            revoked: false,
        }
    }

    /// Pairs over the service.
    pub fn pair_online(&self, desk: &Desk, code: &str) -> blindrelay::Result<device::Paired> {
        desk.block_on(device::pair(PREFIX, code, &self.keys, PHONE.0, PHONE.1))
    }
}
