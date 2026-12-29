#![cfg(all(unix, feature = "window"))]
//! What a test cuts or holds is what the page uses: every WebSocket of the page goes through the
//! route of the test (`phone/route.mjs`), also in a browser that leaves its proxy out, as WebKit on
//! GitHub's Mac did by its logs. One that does not is told at once and by its name, and never looks
//! like a page that is slow.
//!
//! It needs what `phone.rs` needs.

#[allow(dead_code)]
#[path = "phone/browser.rs"]
mod browser;
mod common;
#[allow(dead_code)]
#[path = "relay_lifecycle/computer.rs"]
mod computer;
#[allow(dead_code)]
#[path = "phone/drive.rs"]
mod drive;
#[allow(dead_code)]
#[path = "../examples/folio_phone.rs"]
mod example;
mod relay_common;
#[allow(dead_code)]
#[path = "relay_transport/service.rs"]
mod service;
#[allow(dead_code)]
#[path = "phone/site.rs"]
mod site;
#[allow(dead_code)]
#[path = "relay_transport/wire.rs"]
mod wire;
#[allow(dead_code)]
#[path = "phone/world.rs"]
mod world;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use serde_json::json;

use browser::{Browser, Person, Size};
use world::{World, engines, names, until, world};

/// The words of what fails in `f`.
fn words(f: impl FnOnce()) -> String {
    let failed = catch_unwind(AssertUnwindSafe(f)).expect_err("it must fail");
    *failed.downcast::<String>().unwrap()
}

/// Somebody whose browser goes to the network by itself, whatever proxy it is given.
fn without_proxy(w: &World, b: &Browser, size: Size) -> (Person, String) {
    let name = format!("{}.md", b.engine.name());
    w.shared(&name, &example::text());
    let p = b.person_with("reader", size, &w.url, json!({ "proxied": false }));
    w.enter(&p, &name);
    (p, name)
}

#[test]
fn a_browser_that_leaves_the_proxy_out_is_cut_and_held_all_the_same() {
    let w = world();
    engines(|b, size| {
        let (p, name) = without_proxy(&w, b, size);
        let doc = w.computer.at.doc(&name);
        p.route("hold-calls");
        p.choose("food", 2);
        p.held();
        p.route("cut");
        p.offline();
        assert_eq!(names(&doc), [""; 0], "what was held never came");
        p.route("open");
        until("it came", || names(&doc) == ["pick"]);
        p.delivered();
        // The page asked for the address it was given, and the test sees that one.
        let relay = w.url.replace("http://", "WS ws://");
        let asked = p.asked();
        let lines = asked.iter().filter(|a| a.starts_with("WS ")).collect::<Vec<_>>();
        assert!(
            lines.len() >= 3 && lines.iter().all(|a| a.starts_with(&relay)),
            "{lines:?}"
        );
    });
}

#[test]
fn a_websocket_that_goes_past_the_route_fails_at_once_and_says_so() {
    let w = world();
    w.shared("picnic.md", &example::text());
    engines(|b, size| {
        let past = json!({ "proxied": false, "gated": false });
        let p = b.person_with("reader", size, &w.url, past);
        let code = w.code("picnic.md");
        p.fill(&browser::key("code"), &code);
        let begun = Instant::now();
        let why = words(|| {
            p.press_key("enter");
            p.sees("[data-key=never-there]");
        });
        assert!(begun.elapsed() < relay_common::LONG / 2, "at once: {why}");
        let relay = w.url.replace("http://", "the WebSocket ws://");
        assert!(why.contains(&relay), "{why}");
        assert!(why.contains("went past the route of the test"), "{why}");
        assert!(!why.contains("Timeout"), "{why}");
        assert!(why.contains(r#""websockets":0"#), "{why}");
        // And all that is done after it fails too.
        assert!(words(|| p.online()).contains("went past the route"));
    });
}

#[test]
fn a_failure_says_what_the_route_saw() {
    let w = world();
    engines(|b, size| {
        let (p, name) = without_proxy(&w, b, size);
        p.route("cut");
        p.offline();
        let why = words(|| {
            p.tell("wait", json!({ "at": "[data-key=never-there]", "limit": 100 }));
        });
        for said in [
            "Timeout 100ms",
            r#""how":"cut""#,
            r#""by":"its address""#,
            "by the cut",
            "HTTP/1.1 101",
            "closed 1006",
        ] {
            assert!(why.contains(said), "{name}: no {said} in {why}");
        }
    });
}
