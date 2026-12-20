//! The agent's live status (SPEC §5), never in the document: which questions it works on
//! and when it last listened (`wait`, `review`, `working`). Kept in
//! `.folio/<name>.status.json`; the window watches that file. [`update`] is the one way
//! to change it, so moving it to a socket later touches this file only.

use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use super::store::{Paths, write_atomic};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Working {
    #[serde(default)]
    pub note: String,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Status {
    /// The last `wait`, `review` or `working` call (seconds since 1970).
    #[serde(default)]
    pub last_seen: Option<i64>,
    /// By the question's message id.
    #[serde(default)]
    pub working: BTreeMap<String, Working>,
}

pub fn read(paths: &Paths) -> Status {
    fs::read_to_string(paths.status())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Changes the status and writes it whole. Writers of the document hold its lock; the
/// status is small and the last writer wins.
pub fn update(paths: &Paths, change: impl FnOnce(&mut Status)) -> std::io::Result<()> {
    let mut s = read(paths);
    let before = s.clone();
    change(&mut s);
    if s == before {
        return Ok(());
    }
    write_atomic(&paths.status(), &serde_json::to_string_pretty(&s).unwrap_or_default())
}

/// The agent listens: a `wait`, `review` or `working` call at `now`. Written at most every
/// 10 seconds.
pub fn seen(paths: &Paths, now: i64) -> std::io::Result<()> {
    update(paths, |s| {
        if s.last_seen.is_none_or(|t| now - t >= 10 || now < t) {
            s.last_seen = Some(now);
        }
    })
}
