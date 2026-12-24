//! What the helper does while it lives: it keeps one connection out to the service, answers the
//! devices on it, and follows the access file. It listens on nothing. It leaves when no document
//! is shared; nothing else ends it but the person or the computer.

use std::sync::Arc;
use std::time::Duration;

use blindrelay::daemon::{DaemonConfig, DaemonHandle, spawn};

use super::{Relay, lock};
use crate::host::Result;
use crate::host::share::helper::{Duty, Link, Record};
use crate::host::share::{PREFIX, Share, State};

/// How often it looks at the access file and at its connection.
const LOOK: Duration = Duration::from_millis(100);

/// How many devices it puts out at one look. The library keeps this many for a session that is
/// busy and forgets the oldest of more.
const AT_ONCE: usize = 16;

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
    let mut said = Record::default();
    let mut record = Record {
        pid: std::process::id(),
        since: relay.now(),
        link_since: relay.now(),
        ..Record::default()
    };
    loop {
        match look(&relay, &mut line) {
            Ok((state, out)) => {
                // With more to put out than one look does, the next one goes on.
                if out < AT_ONCE {
                    record.followed = state.generation;
                }
                record.problem = None;
                // The devices hear that they are out before the connection goes.
                if state.documents.is_empty() && out == 0 && duty.leave()? {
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

/// Follows the access file as it is now and ends the sessions of devices without a right; says of
/// how many. Whoever comes in after it reads a file at least as new.
fn look(relay: &Relay, line: &mut Option<Line>) -> Result<(State, usize)> {
    let mut inside = lock(&relay.inner.inside);
    let state = relay.share().state()?;
    follow(relay, line, &state);
    let may = |id: &str| state.devices.iter().any(|d| d.id == id && !d.grants.is_empty());
    let gone: Vec<String> = inside.iter().filter(|id| !may(id)).take(AT_ONCE).cloned().collect();
    for id in &gone {
        if let Some(l) = line {
            l.handle.revoke(id);
        }
        inside.remove(id);
    }
    Ok((state, gone.len()))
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
