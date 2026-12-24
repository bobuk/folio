//! The agent's live status (SPEC §5), never in the document: `status.json` in the document's
//! state, which the window watches. It keeps five things apart, because one says nothing about the
//! next: a reader runs (`watcher`), it was handed an event (`delivered`), the agent said it
//! saw that very event (`acked`, [`Progress::acked`]), it works on it now (`working`,
//! [`Progress::work`]), it finished with it ([`Progress::completed`]).
//!
//! Every change goes through [`update`] under the document's lock.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;

use serde::{Deserialize, Serialize};

use super::Result;
use super::home::DocFile;

use super::events::{Event, EventKind};
use super::owner::Owner;
use super::store::{Lock, Paths, lock, steady, write_atomic};
use folio_core::MessageId;

/// How long a heartbeat or a `working` call counts, in seconds.
pub const FRESH: i64 = 120;
/// A running reader writes its heartbeat this often, in seconds.
const BEAT: i64 = 10;
/// How many records of earlier choices stay.
const PAST: usize = 64;

/// A running `wait` or `review`. It says that a program polls, not that the agent read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watcher {
    /// Since when it runs with no break.
    pub since: i64,
    /// Its last heartbeat, or when it stopped.
    pub at: i64,
    /// It ended in order before the document was done.
    #[serde(default)]
    pub stopped: bool,
}

/// The agent works on a question or an instruction (`folio working --to`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Working {
    #[serde(default)]
    pub note: String,
    pub at: i64,
}

/// The work on a choice, as the agent said it last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    /// The blocks it rewrites and has not revised yet; none when it named none.
    #[serde(default)]
    pub blocks: Vec<String>,
    #[serde(default)]
    pub note: String,
    pub at: i64,
}

/// What the agent did about one choice of the person (`folio working --block --event`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    /// The pick event. A newer pick of the decision makes this record void.
    pub event: u64,
    /// When the agent said first that it saw the choice.
    pub acked: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<Work>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watcher: Option<Watcher>,
    /// The highest event id a reader printed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivered: Option<u64>,
    /// Questions and instructions the agent said it saw, by message id, with the time of the
    /// first call.
    pub acked: BTreeMap<String, i64>,
    /// Questions and instructions it works on, by message id.
    pub working: BTreeMap<String, Working>,
    /// Choices, by decision block.
    pub picks: BTreeMap<String, Progress>,
    /// What it did about choices that are not the current ones any more, the last [`PAST`] of
    /// them: the person may still take one back.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub past: Vec<Progress>,
    /// Why each block marked `rewrite` is: the blocks whose change asked for it.
    pub rewrites: BTreeMap<String, BTreeSet<String>>,
    /// The agent's last call about one event or block (working, answer, suggest, revise).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<i64>,
    /// The run of the agent the person called last ([`super::owner`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<Owner>,
    /// folio 0.1.0: the last `wait`, `review` or `working` call. Read as a heartbeat only.
    #[serde(skip_serializing)]
    last_seen: Option<i64>,
}

impl Status {
    /// The agent's record of pick event `event` on decision `block`.
    pub fn progress(&self, block: &str, event: u64) -> Option<&Progress> {
        self.picks.get(block).filter(|p| p.event == event)
    }

    /// Somebody reads the events of the document at `now`: a `wait` or `review` runs, did not
    /// stop, and its last heartbeat counts.
    pub fn listening(&self, now: i64) -> bool {
        self.watcher.as_ref().is_some_and(|w| !w.stopped && now - w.at < FRESH)
    }

    /// Every time in it at which somebody used the document.
    pub(super) fn times(&self) -> Vec<i64> {
        let work = self.picks.values().filter_map(|p| p.work.as_ref());
        self.watcher
            .iter()
            .map(|w| w.at)
            .chain(self.active)
            .chain(self.last_seen)
            .chain(self.working.values().map(|w| w.at))
            .chain(work.map(|w| w.at))
            .collect()
    }

    /// The agent said something about an event, a block waits for a rewrite, or the person called
    /// an agent.
    pub(super) fn has_words(&self) -> bool {
        let picks = self.picks.is_empty() && self.past.is_empty();
        let silent = self.acked.is_empty() && self.working.is_empty() && picks && self.rewrites.is_empty();
        !silent || self.owner.is_some()
    }

    /// What the agent said about choice `event` of `block`, also when it is not the current one.
    pub fn said_about(&self, block: &str, event: u64) -> Option<&Progress> {
        let past = || self.past.iter().find(|p| p.event == event);
        self.progress(block, event).or_else(past)
    }

    /// Decision `block` has a new current choice: nobody said anything about it yet.
    pub fn choose_again(&mut self, block: &str) {
        self.past.extend(self.picks.remove(block));
        let old = self.past.len().saturating_sub(PAST);
        self.past.drain(..old);
    }

    /// The person gave these messages another kind: what the agent said about them before is
    /// about something else.
    pub fn start_again(&mut self, events: &[Event]) {
        let moved = |e: &&Event| matches!(e.event, EventKind::KindChanged | EventKind::Withdrawn);
        for m in events.iter().filter(moved).filter_map(|e| e.message.as_ref()) {
            self.acked.remove(&m.to_string());
            self.working.remove(&m.to_string());
        }
    }

    /// The last time the agent said that it saw message `id` or works on it.
    pub fn last_word(&self, id: &MessageId) -> Option<i64> {
        let id = id.to_string();
        self.working.get(&id).map(|w| w.at).max(self.acked.get(&id).copied())
    }
}

pub fn read(paths: &Paths) -> Status {
    let mut s: Status = fs::read_to_string(paths.status())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let (None, Some(at)) = (&s.watcher, s.last_seen.take()) {
        s.watcher = Some(Watcher {
            since: at,
            at,
            stopped: false,
        });
    }
    s
}

/// The status where it is in use now.
pub fn of(doc: &DocFile) -> Status {
    steady(doc, read)
}

/// Reads the status, changes it and writes it whole when it differs. The lock is the
/// document's: two writers never lose each other's change.
pub fn update(held: &Lock, change: impl FnOnce(&mut Status)) -> io::Result<()> {
    let mut s = read(held.paths());
    let before = s.clone();
    change(&mut s);
    if s == before {
        return Ok(());
    }
    write_atomic(
        &held.paths().status(),
        serde_json::to_string_pretty(&s).unwrap_or_default(),
    )
}

/// A reader polls at `now`; `start` when it has just begun. Takes the lock only when a
/// heartbeat is due.
pub fn heartbeat(doc: &DocFile, now: i64, start: bool) -> Result<()> {
    let due = |s: &Status| {
        s.watcher
            .as_ref()
            .is_none_or(|w| start || w.stopped || now - w.at >= BEAT || now < w.at)
    };
    if !due(&of(doc)) {
        return Ok(());
    }
    let held = lock(doc, now)?;
    update(&held, |s| {
        let since = match &s.watcher {
            Some(w) if !start && !w.stopped && now - w.at < FRESH => w.since.min(now),
            _ => now,
        };
        s.watcher = Some(Watcher {
            since,
            at: now,
            stopped: false,
        });
    })?;
    Ok(())
}

/// The reader ended in order. Another one that still runs takes it back at its next poll.
pub fn stopped(doc: &DocFile, now: i64) -> Result<()> {
    if !doc.exists() {
        return Ok(());
    }
    let held = lock(doc, now)?;
    update(&held, |s| {
        let since = s.watcher.as_ref().map_or(now, |w| w.since);
        s.watcher = Some(Watcher {
            since,
            at: now,
            stopped: true,
        });
    })?;
    Ok(())
}

/// A reader printed events up to `id`.
pub fn delivered(doc: &DocFile, id: u64, now: i64) -> Result<()> {
    if of(doc).delivered >= Some(id) {
        return Ok(());
    }
    let held = lock(doc, now)?;
    update(&held, |s| s.delivered = s.delivered.max(Some(id)))?;
    Ok(())
}
