//! The computer's end of a shared document (SPEC §10, docs/relay.md): what a paired device may
//! call, and nothing more. The keys, the pairing and the encryption are blindrelay's; the rights
//! are [`crate::host::share`]'s; the document is the file host's, as for the window.
//!
//! The person's right to a document is asked at every call and at every look of a waiting one,
//! from the file the command line and the window write.

pub mod calls;
mod devices;
pub mod helper;
pub mod qr;
pub mod state;

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use blindrelay::daemon::Handler;
use blindrelay::devices::DeviceInfo;
use blindrelay::envelope::{ApiEvent, ApiRequest, ApiResponse};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::broadcast;

use crate::host::actions::Boundary;
use crate::host::share::Share;
use crate::host::{HostError, Result};
use calls::Reply;

/// Seconds since 1970, from this computer or from a test.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;
/// See [`crate::host::actions::GoOn`].
pub type Watch = Arc<dyn Fn(Boundary) -> std::io::Result<()> + Send + Sync>;

/// How long a waiting call waits at most, in milliseconds.
pub const WAIT: u64 = 25_000;
/// A waiting call looks this often.
const LOOK: Duration = Duration::from_millis(200);
/// It reads the document at least at every such look: some of its state goes by the clock.
const EVERY: u32 = 20;
/// How many calls of one device run at once.
const AT_ONCE: usize = 16;
/// A device that called this long ago is still there.
const THERE: Duration = Duration::from_secs(30);

/// The answers to the devices of one person.
#[derive(Clone)]
pub struct Relay {
    inner: Arc<Inner>,
}

struct Inner {
    share: Share,
    clock: Clock,
    watch: Watch,
    calls: Mutex<HashMap<[u8; 32], Calls>>,
    /// The devices that may have a live session, by id: each one the library got an answer about,
    /// until the helper has ended its sessions. It is held while the access file is read for that
    /// answer or for the helper's look, so no device comes in between a look and the next unseen.
    inside: Mutex<BTreeSet<String>>,
    /// blindrelay's own stream. It does not say which device reads it, so nothing goes there.
    events: broadcast::Sender<ApiEvent>,
}

/// The calls of a device.
struct Calls {
    id: String,
    running: usize,
    last: Instant,
}

/// One call while it runs.
struct Running {
    inner: Arc<Inner>,
    key: [u8; 32],
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(c) = lock(&self.inner.calls).get_mut(&self.key) {
            c.running -= 1;
            c.last = Instant::now();
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The body of a waiting call.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Waits {
    /// The version the device has.
    #[serde(default)]
    after: Option<String>,
    /// Milliseconds.
    #[serde(default)]
    wait: Option<u64>,
}

impl Relay {
    pub fn new(share: Share) -> Relay {
        Relay::with(share, Arc::new(crate::host::now), Arc::new(|_| Ok(())))
    }

    /// With a test's clock, and its eye on each step of an action.
    pub fn with(share: Share, clock: Clock, watch: Watch) -> Relay {
        Relay {
            inner: Arc::new(Inner {
                share,
                clock,
                watch,
                calls: Mutex::default(),
                inside: Mutex::default(),
                events: broadcast::channel(1).0,
            }),
        }
    }

    pub fn share(&self) -> &Share {
        &self.inner.share
    }

    fn now(&self) -> i64 {
        (self.inner.clock)()
    }

    /// The devices that are there now: a call of theirs runs, or did a moment ago.
    pub fn there(&self) -> Vec<String> {
        let calls = lock(&self.inner.calls);
        let there = calls.values().filter(|c| c.running > 0 || c.last.elapsed() < THERE);
        let mut ids: Vec<String> = there.map(|c| c.id.clone()).collect();
        ids.sort();
        ids
    }

    fn begin(&self, device: &DeviceInfo) -> Option<Running> {
        let mut calls = lock(&self.inner.calls);
        let c = calls.entry(device.key).or_insert_with(|| Calls {
            id: device.id.clone(),
            running: 0,
            last: Instant::now(),
        });
        if c.running >= AT_ONCE {
            return None;
        }
        c.running += 1;
        Some(Running {
            inner: self.inner.clone(),
            key: device.key,
        })
    }

    /// Answers one call of the device with the proved key `key`.
    pub async fn answer(&self, key: [u8; 32], req: ApiRequest) -> Reply {
        let path: Vec<&str> = req.path.split('/').collect();
        let relay = self.clone();
        match (req.method.as_str(), path.as_slice(), req.body) {
            ("GET", ["", "documents"], None) => read(move || relay.documents(&key)).await,
            ("GET", ["", "documents", id], None) => {
                let id = id.to_string();
                read(move || Ok(relay.look(&key, &id)?.map(|s| Reply::ok(s.body)))).await
            }
            ("GET", ["", "documents", id, "changes"], body) => {
                match serde_json::from_value(body.unwrap_or_else(|| json!({}))) {
                    Ok(w) => self.changes(key, id.to_string(), w).await,
                    Err(e) => Reply::malformed(&e.to_string()),
                }
            }
            ("POST", ["", "documents", id, "actions"], Some(body)) => {
                let id = id.to_string();
                read(move || calls::act(&relay, &key, &id, body)).await
            }
            ("GET", ["", "documents", id, "actions", action], None) => {
                let (id, action) = (id.to_string(), action.to_string());
                read(move || calls::saved(&relay, &key, &id, &action)).await
            }
            _ => Reply::refused(404, "no_call", "folio has no such call"),
        }
    }

    /// The documents this device may open, by their ids.
    fn documents(&self, key: &[u8; 32]) -> Result<Option<Reply>> {
        let Some(device) = self.share().active(key)? else {
            return Ok(None);
        };
        let mut all = Vec::new();
        for g in &device.grants {
            // Each one asked again: the right may have gone since the list was read.
            if let Some(p) = self.share().permit(key, &g.document)? {
                all.push(state::line(&p.doc, &g.document));
            }
        }
        Ok(Some(Reply::ok(json!({ "documents": all }))))
    }

    /// The document as it is now, for a device that may see it while it is read.
    fn look(&self, key: &[u8; 32], id: &str) -> Result<Option<state::State>> {
        let Some(p) = self.share().permit(key, id)? else {
            return Ok(None);
        };
        state::of(&p.doc, id, self.now()).map(Some)
    }

    /// Waits until the document is not `after` any more. The right to it is asked at every look,
    /// so a wait ends with the right.
    async fn changes(&self, key: [u8; 32], id: String, w: Waits) -> Reply {
        let end = tokio::time::Instant::now() + Duration::from_millis(w.wait.unwrap_or(WAIT).min(WAIT));
        let mut seen = None;
        let mut looks = 0u32;
        loop {
            let (relay, id, after) = (self.clone(), id.clone(), w.after.clone());
            let last = seen.take().filter(|_| !looks.is_multiple_of(EVERY));
            let step = move || {
                let Some(p) = relay.share().permit(&key, &id)? else {
                    return Ok(None);
                };
                let now = state::stamps(&p.doc);
                if last.as_ref() == Some(&now) {
                    return Ok(Some((now, None)));
                }
                let s = state::of(&p.doc, &id, relay.now())?;
                let new = (after.as_ref() != Some(&s.version)).then_some(s);
                Ok(Some((now, new)))
            };
            match blocking(step).await {
                Err(e) => return Reply::error(&e),
                Ok(None) => return Reply::no_document(),
                Ok(Some((_, Some(s)))) => return Reply::ok(s.body),
                Ok(Some((now, None))) => seen = Some(now),
            }
            looks += 1;
            if tokio::time::Instant::now() >= end {
                return Reply::ok(json!({ "version": w.after, "unchanged": true }));
            }
            tokio::time::sleep_until((tokio::time::Instant::now() + LOOK).min(end)).await;
        }
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    let failed = |_| HostError::Io(std::io::Error::other("the call broke off"));
    tokio::task::spawn_blocking(f).await.map_err(failed)?
}

/// Runs a call that reads files; `None` is a document the device may not know of.
async fn read(f: impl FnOnce() -> Result<Option<Reply>> + Send + 'static) -> Reply {
    match blocking(f).await {
        Ok(r) => r.unwrap_or_else(Reply::no_document),
        Err(e) => Reply::error(&e),
    }
}

impl Handler for Relay {
    fn request(
        &self,
        device: DeviceInfo,
        req: ApiRequest,
    ) -> std::pin::Pin<Box<dyn Future<Output = ApiResponse> + Send + 'static>> {
        let relay = self.clone();
        Box::pin(async move {
            let Reply { status, body } = match relay.begin(&device) {
                Some(_running) => relay.answer(device.key, req).await,
                None => Reply::refused(429, "busy", "too many calls at once"),
            };
            ApiResponse { status, body }
        })
    }

    fn events_since(&self, _: u64) -> Vec<ApiEvent> {
        Vec::new()
    }

    fn subscribe(&self) -> broadcast::Receiver<ApiEvent> {
        self.inner.events.subscribe()
    }
}
