//! What the person sees of their sharing, the same for the command line and the window.

use std::path::PathBuf;

use serde::Serialize;

use super::helper::{Helper, Link, Record};
use super::{Device, Share, State};
use crate::host::Result;

/// The helper in one word, with its connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Running {
    Stopped,
    Starting,
    Connecting,
    Connected,
    Lost,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Open {
    /// The invitation's id: what `cancel` takes. Its code is not shown again.
    pub id: String,
    pub expires: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SharedDocument {
    pub id: String,
    pub path: PathBuf,
    /// The file is where it was.
    pub there: bool,
    pub invitations: Vec<Open>,
    /// The devices that may open it, by id.
    pub devices: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Admitted {
    pub id: String,
    /// The device's own words about itself: anybody can take any name.
    pub name: String,
    pub kind: String,
    pub admitted: i64,
    pub connected: bool,
    /// The documents it may open; none: it was let in before.
    pub documents: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Overview {
    pub address: Option<String>,
    pub helper: Running,
    /// Its process, since when the connection is so, and how often it broke.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_since: Option<i64>,
    pub breaks: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    pub documents: Vec<SharedDocument>,
    pub devices: Vec<Admitted>,
}

impl Share {
    /// Everything at `now`. It changes nothing and starts nothing.
    pub fn overview(&self, now: i64) -> Result<Overview> {
        let state = self.state()?;
        let helper = self.helper()?;
        let record = match &helper {
            Helper::Running(r) => Some(r),
            _ => None,
        };
        let documents = state.documents.iter().map(|d| SharedDocument {
            id: d.id.clone(),
            path: d.path.clone(),
            there: d.path.is_file(),
            invitations: open(&state, &d.id, now),
            devices: state
                .devices
                .iter()
                .filter(|v| v.may_open(&d.id))
                .map(|v| v.id.clone())
                .collect(),
        });
        Ok(Overview {
            address: state.address.clone(),
            helper: match &helper {
                Helper::Stopped => Running::Stopped,
                Helper::Starting => Running::Starting,
                Helper::Running(r) => match r.link {
                    Link::Connecting => Running::Connecting,
                    Link::Connected => Running::Connected,
                    Link::Lost => Running::Lost,
                },
            },
            pid: record.map(|r| r.pid),
            link_since: record.map(|r| r.link_since),
            breaks: record.map_or(0, |r| r.breaks),
            problem: record.and_then(|r| r.problem.clone()),
            documents: documents.collect(),
            devices: state.devices.iter().map(|d| admitted(&state, d, record)).collect(),
        })
    }
}

fn open(state: &State, document: &str, now: i64) -> Vec<Open> {
    let all = state.open_invitations(document, now).into_iter();
    all.map(|(id, expires)| Open { id, expires }).collect()
}

fn admitted(state: &State, d: &Device, helper: Option<&Record>) -> Admitted {
    let documents = state.documents.iter().filter(|s| d.may_open(&s.id));
    Admitted {
        id: d.id.clone(),
        name: d.name.clone(),
        kind: d.kind.clone(),
        admitted: d.admitted,
        connected: !d.grants.is_empty() && helper.is_some_and(|r| r.connected.contains(&d.id)),
        documents: documents.map(|s| s.path.clone()).collect(),
    }
}
