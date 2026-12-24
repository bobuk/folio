//! Who answers a document (SPEC §5.1). Most agents come by themselves and say nothing about who
//! they are. When the person calls one, its run owns the document: `owner` in the status file
//! has its id, and the called agent's commands have the same id in `FOLIO_RUN`.
//!
//! Every write of an agent is checked here under the document's lock, so an agent that was
//! silent and comes back late cannot answer beside the called one. It answers again once the run
//! is over and it has read the queue anew.

use std::io;
use std::path::Path;

use folio_core::{Author, Document, Kind, Op};
use serde::{Deserialize, Serialize};

use super::binding::{Env, Home};
use super::status::{self, Status};
use super::store::{Lock, Paths};
use super::{HostError, Result};

/// The variable that tells folio's commands which run calls them.
pub const RUN: &str = "FOLIO_RUN";

/// The last run the person called for the document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    pub run: String,
    pub since: i64,
    /// When the run ended; until then nobody else answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<i64>,
    /// An agent that came by itself has read the queue since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub returned: bool,
}

/// Whoever runs a command: an agent the person called, or anybody else.
#[derive(Clone, Debug, Default)]
pub struct Me {
    run: Option<String>,
    home: Option<Home>,
}

impl Me {
    pub fn of(env: &Env) -> Me {
        let run = env.get(std::ffi::OsStr::new(RUN)).filter(|r| !r.is_empty());
        Me {
            run: run.map(|r| r.to_string_lossy().into_owned()),
            home: Home::of(env),
        }
    }

    pub fn from_env() -> Me {
        Me::of(&std::env::vars_os().collect())
    }

    /// The agent of run `id`.
    pub fn of_run(id: &str) -> Me {
        Me {
            run: Some(id.to_string()),
            home: None,
        }
    }

    pub fn called(&self) -> bool {
        self.run.is_some()
    }

    fn owns(&self, o: &Owner) -> bool {
        self.run.as_ref() == Some(&o.run)
    }

    /// The process that kept run `o` is gone without a word: nobody holds its lock.
    fn lost(&self, paths: &Paths, o: &Owner) -> bool {
        let place = self.home.as_ref().and_then(|h| h.place(&paths.file).ok());
        o.over.is_none() && place.is_some_and(|p| p.run_lock().exists() && !p.held(&p.run_lock()))
    }
}

fn taken() -> HostError {
    HostError::Taken("the person called an agent for this document: it answers now".into())
}

/// `me` may do `op` on `doc` now. Only the ops of agents are the owner's; a called agent does no
/// op of the person.
pub(super) fn check(me: &Me, paths: &Paths, doc: &Document, op: &Op) -> Result<()> {
    if op.by == Author::Person {
        return match me.called() {
            true => Err(HostError::Refused("only the person does this, in their window".into())),
            false => Ok(()),
        };
    }
    let s = status::read(paths);
    speaks(me, paths, &s)?;
    let Kind::Answer {
        thread,
        to: Some(to),
        text,
    } = &op.kind
    else {
        return Ok(());
    };
    // Two agents may have read one question.
    let answered = |t: &folio_core::Thread| {
        t.messages
            .iter()
            .any(|m| m.in_reply_to.as_ref() == Some(to) && m.author == Author::Agent && m.text != *text)
    };
    if s.owner.is_some() && doc.thread(thread).is_some_and(answered) {
        return Err(HostError::Refused(format!("{to} has its answer already")));
    }
    Ok(())
}

/// `me` may speak as the agent of the document.
pub(super) fn speaks(me: &Me, paths: &Paths, s: &Status) -> Result<()> {
    match &s.owner {
        Some(o) if me.owns(o) && o.over.is_none() => Ok(()),
        _ if me.called() => Err(HostError::Taken(
            "this call is over: stop, and write nothing more".into(),
        )),
        None => Ok(()),
        Some(o) if o.over.is_none() && !me.lost(paths, o) => Err(taken()),
        Some(o) if !o.returned => Err(HostError::Taken(
            "an agent the person called has answered here since: read the queue again (`folio wait`) first".into(),
        )),
        Some(_) => Ok(()),
    }
}

/// A reader of `me` starts: it may read when no other agent answers. Reading the queue anew after
/// a run gives an agent that came by itself its voice back. Returns the run it knows of.
pub(super) fn reads(held: &Lock, paths: &Paths, me: &Me, now: i64) -> Result<Option<String>> {
    let s = status::read(paths);
    let Some(o) = &s.owner else {
        return match me.called() {
            true => speaks(me, paths, &s).map(|()| None),
            false => Ok(None),
        };
    };
    if me.owns(o) || me.called() {
        speaks(me, paths, &s)?;
    } else if o.over.is_none() && !me.lost(paths, o) {
        return Err(taken());
    } else if !o.returned {
        status::update(held, paths, |s| {
            if let Some(o) = &mut s.owner {
                o.over.get_or_insert(now);
                o.returned = true;
            }
        })?;
    }
    Ok(Some(o.run.clone()))
}

/// The reader that started when `run` was the last one goes on: nobody was called since.
pub(super) fn still(paths: &Paths, run: Option<&String>) -> Result<()> {
    match status::read(paths).owner {
        Some(o) if Some(&o.run) != run => Err(taken()),
        _ => Ok(()),
    }
}

/// Run `id` answers the document from `now` on.
pub fn take(held: &Lock, paths: &Paths, id: &str, now: i64) -> io::Result<()> {
    status::update(held, paths, |s| {
        s.owner = Some(Owner {
            run: id.to_string(),
            since: now,
            over: None,
            returned: false,
        });
        s.watcher = Some(status::Watcher {
            since: now,
            at: now,
            stopped: false,
        });
    })
}

/// Run `id` is over; the window hears that nobody watches. Another run is left as it is.
pub fn release(held: &Lock, paths: &Paths, id: &str, now: i64) -> io::Result<()> {
    status::update(held, paths, |s| {
        let Some(o) = s.owner.as_mut().filter(|o| o.run == id && o.over.is_none()) else {
            return;
        };
        o.over = Some(now);
        s.watcher = Some(status::Watcher {
            since: o.since,
            at: now,
            stopped: true,
        });
    })
}

/// The run that answers `file` as its status says.
pub fn of(file: &Path) -> Option<Owner> {
    status::read(&Paths::of(file)).owner
}
