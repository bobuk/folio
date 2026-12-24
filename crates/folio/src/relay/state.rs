//! The document as a device gets it: the same document, readiness and agent state the window
//! draws from, with no path and no private file of this computer in it.

use std::path::Path;
use std::time::SystemTime;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::host::share::hex;
use crate::host::status::{self, FRESH};
use crate::host::store::steady;
use crate::host::{self, DocFile, Result, annotations, events};

/// A document with the name of this very state of it.
pub struct State {
    pub version: String,
    pub body: Value,
}

/// The document's line in the list.
pub fn line(doc: &DocFile, id: &str) -> Value {
    match host::document(doc) {
        Ok(d) => json!({ "id": id, "title": d.meta.title, "done": d.done() }),
        // It is there and the device may open it, but not now.
        Err(_) => json!({ "id": id, "title": null, "unreadable": true }),
    }
}

/// The document `id` at `now`.
pub fn of(doc: &DocFile, id: &str, now: i64) -> Result<State> {
    let s = host::load(doc)?;
    let agent = status::of(doc);
    let fresh = |at: i64| now - at < FRESH;
    let working = agent.working.iter().filter(|(_, w)| fresh(w.at));
    let working: Vec<Value> = working
        .map(|(message, w)| json!({ "message": message, "note": w.note }))
        .collect();
    let d = s.document();
    let mut body = json!({
        "id": id,
        "title": d.meta.title,
        "done": d.done(),
        "document": d,
        "text_edits": !annotations::ordinary(doc),
        "versions": s.versions,
        "readiness": s.readiness,
        "ready": s.readiness.ready(),
        "pending": events::pending(d).iter().map(|p| &p.message).collect::<Vec<_>>(),
        "agent": { "listening": agent.listening(now), "working": working },
        "outcome": d.done().then(|| d.outcome()),
    });
    let version = hex(&Sha256::digest(body.to_string())[..16]);
    body["version"] = json!(version);
    Ok(State { version, body })
}

type Stamp = Option<(SystemTime, u64)>;

/// Changes whenever somebody writes what [`of`] reads.
pub fn stamps(doc: &DocFile) -> [Stamp; 3] {
    let stamp = |p: &Path| {
        let m = std::fs::metadata(p).ok()?;
        Some((m.modified().ok()?, m.len()))
    };
    steady(doc, |p| [stamp(&p.file), stamp(&p.annotations()), stamp(&p.status())])
}
