//! When the helper ends.

use folio::host::share::helper::{Helper, Link, PATIENCE};
use folio::host::{self};
use serde_json::json;

use super::computer::{computer, kill, lives, question};
use crate::common::names;

pub fn the_last_document() {
    let c = computer();
    let (url, service, _) = c.sharing();
    c.file("b.md", "berry");
    c.ok(&["on", "b.md"]);
    let phone = c.phone("a.md");
    let pid = c.record().unwrap().pid;
    c.ok(&["off", "a.md"]);
    assert_eq!(c.record().unwrap().pid, pid, "a document is left");
    c.ok(&["off", "b.md"]);
    c.stopped();
    while !service.daemon_ids().is_empty() {
        std::thread::yield_now();
    }
    assert!(!names(c.at.home().state()).iter().any(|n| n.ends_with("helper.json")));
    // On again there is a new one, and the old device is a stranger to it.
    c.ok(&["on", "a.md"]);
    assert_ne!(c.linked(Link::Connected).pid, pid);
    assert!(c.connect(&url, &phone).is_err());
}

pub fn stop() {
    let c = computer();
    let (url, _service, _) = c.sharing();
    c.file("b.md", "berry");
    c.ok(&["on", "b.md"]);
    let phone = c.phone("a.md");
    let open = c.ok(&["invite", "b.md", "--json"]);
    let pid = c.record().unwrap().pid;
    c.ok(&["stop"]);
    assert_eq!(
        c.share.helper().unwrap(),
        Helper::Stopped,
        "it is gone when the command ends"
    );
    let o = c.overview();
    assert!(o.documents.is_empty(), "all access is off");
    assert_eq!(o.devices.len(), 1, "the device stays in the list of before");
    assert!(o.devices[0].documents.is_empty());
    // Nothing brings it back but the person: neither a window that opens nor a command.
    c.share.ensure().unwrap();
    c.ok(&["status"]);
    c.ok(&["devices"]);
    assert_eq!(c.run(&["share", "invite", "a.md"]).code, 4);
    assert_eq!(c.share.helper().unwrap(), Helper::Stopped);
    c.ok(&["stop"]);
    c.ok(&["on", "a.md"]);
    assert_ne!(c.linked(Link::Connected).pid, pid);
    assert!(c.connect(&url, &phone).is_err());
    let code = open.split('"').find(|p| p.starts_with("folio1:")).unwrap().to_string();
    let late = crate::relay_common::Phone::new();
    let pair = blindrelay::device::pair("folio1", &code, &late.keys, "late", "phone");
    assert!(c.threads.block_on(pair).is_err(), "its invitations went too");
}

/// The process stands still, so it cannot leave by itself.
pub fn one_that_hangs() {
    use rustix::process::{Pid, Signal, kill_process};
    let c = computer();
    let (_url, _service, _) = c.sharing();
    let pid = c.record().unwrap().pid;
    kill_process(Pid::from_raw(pid as i32).unwrap(), Signal::STOP).unwrap();
    // With the access off first, a helper that goes on later finds nothing to do.
    c.share.stop(host::now(), std::time::Duration::from_millis(50)).unwrap();
    assert_eq!(c.share.helper().unwrap(), Helper::Stopped);
    assert!(c.share.state().unwrap().documents.is_empty());
}

pub fn killed() {
    let c = computer();
    let (url, _service, doc) = c.sharing();
    let phone = c.phone("a.md");
    let id = c.overview().documents[0].id.clone();
    let s = c.connect(&url, &phone).unwrap();
    let op = json!({ "do": "ask", "block": "goal", "text": "why?" });
    let body = json!({ "action": "action-01", "op": op });
    let path = format!("/documents/{id}/actions");
    let act = |s: &blindrelay::device::DeviceSession| {
        let r = c
            .threads
            .block_on(s.request("POST", &path, Some(body.clone())))
            .unwrap();
        (r.status, r.body)
    };
    let first = act(&s);
    assert_eq!(first.0, 200);
    let pid = c.record().unwrap().pid;
    kill(pid);
    c.stopped();
    assert!(c.connect(&url, &phone).is_err(), "nobody is there");
    // A window that opens, or any command that shares, starts it again.
    c.share.ensure().unwrap();
    let new = c.linked(Link::Connected).pid;
    assert!(new != pid && lives(new));
    let s = c.connect(&url, &phone).unwrap();
    assert_eq!(act(&s), first, "the answer of before");
    assert_eq!(host::events_since(&doc, None).0.len(), 1);
}

pub fn revoked_by_command() {
    let c = computer();
    let (url, _service, doc) = c.sharing();
    let (one, two) = (c.phone("a.md"), c.phone("a.md"));
    let (first, second) = (c.connect(&url, &one).unwrap(), c.connect(&url, &two).unwrap());
    let mut stream = c.threads.block_on(first.subscribe(0)).unwrap();
    assert_eq!(c.get(&first, "/documents").0, 200);
    c.ok(&["revoke", &one.id()]);
    let now = c.share.state().unwrap().generation;
    assert!(
        c.record().unwrap().followed >= now,
        "the helper has followed when the command ends"
    );
    assert_eq!(c.threads.block_on(stream.recv()), None);
    assert!(first.revoked());
    assert!(c.connect(&url, &one).is_err());
    assert_eq!(c.get(&second, "/documents").0, 200);
    host::apply(&doc, folio_core::Op::person(question("still here?")), host::now()).unwrap();
    assert!(c.share.followed(now, PATIENCE).unwrap());
}
