//! What the helper does while it lives: it keeps one connection out to the service, answers the
//! devices on it, and follows the access file. It listens on nothing. It leaves when no document
//! is shared; nothing else ends it but the person or the computer.

use std::collections::BTreeSet;
use std::mem;
use std::sync::Arc;
use std::time::Duration;

use blindrelay::daemon::{DaemonConfig, DaemonHandle, spawn};

use super::{Relay, lock};
use crate::host::Result;
use crate::host::share::helper::{Duty, Link, Record};
use crate::host::share::{PREFIX, Share, State};

/// How often it looks at the access file and at its connection.
const LOOK: Duration = Duration::from_millis(100);

/// What devices see as the name of the computer: not its own.
const NAME: &str = "folio";

/// `folio share helper`: runs until nothing is shared.
pub fn run(share: &Share) -> Result<()> {
    let duty = Duty::inherited(share)?;
    // It lives longer than the terminal it was started from.
    #[cfg(unix)]
    let _ = rustix::process::setsid();
    // blindrelay leaves the choice of the crypto behind TLS to its program.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let threads = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let out = threads.block_on(serve(Relay::new(share.clone()), duty));
    threads.shutdown_background();
    out
}

/// The connection to one address.
struct Line {
    address: String,
    handle: DaemonHandle,
}

/// The helper's work, for [`run`] and for a test that is the helper itself.
pub async fn serve(relay: Relay, duty: Duty) -> Result<()> {
    let mut line: Option<Line> = None;
    // Whoever had a right at the last look.
    let mut inside = BTreeSet::new();
    let mut said = Record::default();
    let mut record = Record {
        pid: std::process::id(),
        since: relay.now(),
        link_since: relay.now(),
        ..Record::default()
    };
    loop {
        match relay.share().state() {
            Ok(state) => {
                follow(&relay, &mut line, &state);
                let now = active(&state);
                let gone: Vec<String> = inside.difference(&now).cloned().collect();
                let out = mem::take(&mut *lock(&relay.inner.evicted));
                if let Some(l) = &line {
                    for id in gone.iter().chain(&out) {
                        l.handle.revoke(id);
                    }
                }
                inside = now;
                record.followed = state.generation;
                record.problem = None;
                // The devices hear that they are out before the connection goes.
                if state.documents.is_empty() && gone.is_empty() && duty.leave()? {
                    return Ok(());
                }
            }
            // Nobody has a right while the file does not read; the person sees why.
            Err(e) => record.problem = Some(e.to_string()),
        }
        let up = match &line {
            Some(l) => l.handle.connected(Duration::ZERO).await.is_ok(),
            None => false,
        };
        see(&mut record, up, relay.now());
        record.connected = relay.there();
        if record != said && duty.say(&record).is_ok() {
            said = record.clone();
        }
        tokio::time::sleep(LOOK).await;
    }
}

fn active(state: &State) -> BTreeSet<String> {
    let inside = state.devices.iter().filter(|d| !d.grants.is_empty());
    inside.map(|d| d.id.clone()).collect()
}

/// Goes to the address the person set.
fn follow(relay: &Relay, line: &mut Option<Line>, state: &State) {
    let wanted = state.address.as_ref().zip(state.keys());
    let Some((address, keys)) = wanted else {
        *line = None;
        return;
    };
    if line.as_ref().is_some_and(|l| l.address == *address) {
        return;
    }
    // The old one first: the service has one line of a computer.
    *line = None;
    let handle = spawn(DaemonConfig {
        relay: blindrelay::relay_url(address),
        prefix: PREFIX.into(),
        name: NAME.into(),
        keys,
        handler: Arc::new(relay.clone()),
        devices: Arc::new(relay.clone()),
    });
    *line = Some(Line {
        address: address.clone(),
        handle,
    });
}

/// Keeps what the connection is. A break shows also when the line was up again before the next look.
fn see(r: &mut Record, up: bool, now: i64) {
    let link = match (up, r.link) {
        (true, _) => Link::Connected,
        (false, Link::Connecting) => Link::Connecting,
        (false, _) => Link::Lost,
    };
    if link != r.link {
        r.breaks += u32::from(link == Link::Lost);
        (r.link, r.link_since) = (link, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_lost_only_after_it_was_there() {
        let mut r = Record::default();
        see(&mut r, false, 1);
        assert_eq!((r.link, r.breaks), (Link::Connecting, 0));
        see(&mut r, true, 2);
        see(&mut r, false, 3);
        see(&mut r, false, 4);
        assert_eq!((r.link, r.link_since, r.breaks), (Link::Lost, 3, 1));
        see(&mut r, true, 5);
        assert_eq!((r.link, r.link_since, r.breaks), (Link::Connected, 5, 1));
    }
}
