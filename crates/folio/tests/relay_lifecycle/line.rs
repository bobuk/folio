//! The helper's connection.

use std::io::Read;

use blindrelay::server::{Limits, Relay as Service, serve};
use folio::host;
use folio::host::share::helper::Link;
use folio::host::share::overview::Running;
use folio_core::Op;

use super::computer::{computer, question};
use crate::common::folio;

/// A service on a port of ours, so that another one can take the place.
fn serving(listener: std::net::TcpListener) -> tokio::runtime::Runtime {
    // Its own threads: with them the service and every connection of it go at once.
    let threads = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    listener.set_nonblocking(true).unwrap();
    threads.spawn(async {
        let listener = tokio::net::TcpListener::from_std(listener).unwrap();
        serve(listener, Service::new(Limits::default())).await
    });
    threads
}

pub fn lost_and_back() {
    let c = computer();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    let url = format!("ws://{at}");
    let service = serving(listener);
    let doc = c.file("a.md", "apple");
    c.ok(&["address", &url]);
    c.ok(&["on", "a.md"]);
    let pid = c.linked(Link::Connected).pid;
    let phone = c.phone("a.md");
    service.shutdown_background();
    let r = c.linked(Link::Lost);
    assert_eq!((r.breaks, r.pid), (1, pid));
    assert_eq!(c.overview().helper, Running::Lost);
    assert!(c.ok(&["status"]).contains("connection lost"));
    // The document does not wait for the network.
    host::apply(&doc, Op::person(question("anybody?")), host::now()).unwrap();
    assert_eq!(
        folio(&c.at.path(), &["answer", "a.md", "--to", "t0001.1", "me"], None).code,
        0
    );
    // The port may be held a moment by the connections of before.
    let listener = loop {
        match std::net::TcpListener::bind(at) {
            Ok(l) => break l,
            Err(_) => std::thread::yield_now(),
        }
    };
    let service = serving(listener);
    let r = c.linked(Link::Connected);
    assert_eq!((r.breaks, r.pid), (1, pid), "the same helper, by itself");
    let s = c.connect(&url, &phone).unwrap();
    let id = c.overview().documents[0].id.clone();
    let (status, now) = c.get(&s, &format!("/documents/{id}"));
    assert_eq!(status, 200);
    assert!(now.to_string().contains("anybody?"), "it has what came meanwhile");
    drop(s);
    service.shutdown_background();
}

pub fn another_service() {
    let c = computer();
    let (url, first, _) = c.sharing();
    let phone = c.phone("a.md");
    let open = c.ok(&["invite", "a.md", "--json"]);
    let (other, second) = c.service();
    c.ok(&["address", &other]);
    let me = first.daemon_ids();
    while second.daemon_ids().is_empty() || !first.daemon_ids().is_empty() {
        std::thread::yield_now();
    }
    assert_eq!(second.daemon_ids(), me, "with the same key");
    assert!(c.connect(&other, &phone).is_ok(), "the devices keep their rights");
    assert!(c.connect(&url, &phone).is_err());
    assert!(
        !open.is_empty() && c.overview().documents[0].invitations.is_empty(),
        "its codes are void"
    );
}

pub fn the_document_goes_on() {
    let c = computer();
    // A port nobody is at.
    let free = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let doc = c.file("a.md", "apple");
    c.ok(&["address", &format!("ws://{free}")]);
    c.ok(&["on", "a.md"]);
    assert_eq!(c.linked(Link::Connecting).breaks, 0);
    let dir = c.at.path();
    let run = |args: &[&str]| {
        let r = folio(&dir, args, None);
        assert_eq!(r.code, 0, "{args:?}: {}", r.err);
        r.out
    };
    run(&["ask", "a.md", "goal", "why?"]);
    assert!(run(&["pending", "a.md", "--json"]).contains("why?"));
    assert!(run(&["wait", "a.md", "--timeout", "0", "--json"]).contains("question"));
    run(&["answer", "a.md", "--to", "t0001.1", "because"]);
    run(&["pick", "a.md", "store", "2", "--as", "person"]);
    assert_eq!(host::events_since(&doc, None).0.len(), 2);
    assert_eq!(c.linked(Link::Connecting).link, Link::Connecting);
    c.ok(&["off", "--all"]);
    c.stopped();
}

/// blindrelay brings no crypto for TLS, so without folio's own the helper would never connect.
pub fn tls() {
    let c = computer();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    c.file("a.md", "apple");
    c.ok(&["address", &format!("wss://localhost:{port}")]);
    c.ok(&["on", "a.md"]);
    let (mut s, _) = listener.accept().unwrap();
    let mut hello = [0; 6];
    s.read_exact(&mut hello).unwrap();
    assert_eq!((hello[0], hello[1], hello[5]), (22, 3, 1), "a ClientHello of TLS");
}

/// Only Linux tells it without a program of its own.
#[cfg(target_os = "linux")]
pub fn it_listens_on_nothing() {
    let c = computer();
    let (_url, _service, _) = c.sharing();
    let pid = c.record().unwrap().pid;
    let fds = std::fs::read_dir(format!("/proc/{pid}/fd")).unwrap().flatten();
    let links = fds.filter_map(|e| std::fs::read_link(e.path()).ok());
    let sockets: Vec<String> = links
        .filter_map(|l| Some(l.to_str()?.strip_prefix("socket:[")?.trim_end_matches(']').to_string()))
        .collect();
    let mut states = Vec::new();
    for table in ["tcp", "tcp6", "udp", "udp6"] {
        let text = std::fs::read_to_string(format!("/proc/{pid}/net/{table}")).unwrap_or_default();
        for row in text.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>()) {
            if sockets.iter().any(|s| s == row[9]) {
                states.push(format!("{table} {}", row[3]));
            }
        }
    }
    assert_eq!(states, ["tcp 01"], "one connection out, and no listening socket");
}
