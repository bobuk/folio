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
use std::time::{Duration, Instant};

use serde_json::json;

use browser::{Browser, Person, Size};
use service::Service;
use wire::Wire;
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
            r#"the worker: {"registration":"#,
        ] {
            assert!(why.contains(said), "{name}: no {said} in {why}");
        }
    });
}

/// The page in a folder of its own, for a test that spoils a file of it, and a watch before its service.
fn own_site() -> (tempfile::TempDir, Service, Wire) {
    let folder = tempfile::tempdir().unwrap();
    for file in std::fs::read_dir(site::site()).unwrap().map(Result::unwrap) {
        std::fs::copy(file.path(), folder.path().join(file.file_name())).unwrap();
    }
    let app = format!("127.0.0.1={}", folder.path().display());
    let service = Service::start(folder.path(), &["--listen", "127.0.0.1:0", "--app", &app]);
    let wire = Wire::before(service.port);
    (folder, service, wire)
}

/// The page keeps to itself what the browser answered: the person can do nothing about it. A test that
/// fails for want of a worker says it.
#[test]
fn a_failure_says_what_the_browser_answered_to_each_install() {
    engines(|b, size| {
        let (folder, _service, wire) = own_site();
        std::fs::remove_file(folder.path().join("sw.js")).unwrap();
        let p = b.person("reader", size, &format!("http://127.0.0.1:{}/", wire.port));
        assert!(wire.sees(relay_common::LONG, |seen| seen.asked_for("/sw.js") >= 2));
        let about = p.about();
        let line = about.lines().find_map(|l| l.strip_prefix("its install: ")).unwrap();
        let install: serde_json::Value = serde_json::from_str(line).unwrap();
        let tries = install["register"].as_array().unwrap();
        assert!(tries.len() >= 2, "{about}");
        assert!(tries[0]["answer"].as_str().unwrap().contains("Error: "), "{about}");
        assert!(tries[0]["after"].is_u64() && install["drawn"].is_u64(), "{about}");
        assert!(!p.text("body").contains("Error"), "{about}");
    });
}

/// After a page that was left alone did not ask for its worker: whether it, or a new one, does when
/// somebody touches it every second, and whether a new one does when nobody touches it. A page that
/// asks only when it is touched slept; a new one that asks in both cases had a browser that began slowly.
/// It changes nothing in the failure: the first page had its time.
fn what_helps(p: &Person, wire: &Wire, url: &str) -> String {
    let new = |who: &str| p.browser.person(who, p.size, url);
    let tell = |what: &str, touched: bool, open: &dyn Fn() -> Person| {
        let before = wire.seen().asked_for("/sw.js");
        let begun = Instant::now();
        let p = open();
        let asked = (0..10).any(|_| {
            if touched {
                p.press_key("code");
            }
            wire.sees(Duration::from_secs(1), |seen| seen.asked_for("/sw.js") > before)
        });
        let how = if asked {
            "asked for /sw.js"
        } else {
            "did not ask for /sw.js"
        };
        format!("{what} {how} in {:?}\n", begun.elapsed())
    };
    [
        tell("the same page, touched,", true, &|| p.clone()),
        tell("a new page, touched,", true, &|| new("touched")),
        tell("a new page, left alone,", false, &|| new("alone")),
    ]
    .concat()
}

/// A file that is of another build, or did not come, ends the install of the worker. The browser
/// leaves it at that, and the page looks well until somebody opens it with no connection.
#[test]
fn a_page_whose_worker_was_not_installed_tries_again() {
    engines(|b, size| {
        let (folder, _service, wire) = own_site();
        let style = folder.path().join("style.css");
        let right = std::fs::read(&style).unwrap();
        std::fs::write(&style, [&right[..], b"/* another build */"].concat()).unwrap();
        let url = format!("http://127.0.0.1:{}/", wire.port);
        let p = b.person("reader", size, &url);
        // What the service is asked for, also by a browser that leaves the proxy out.
        let again = wire.sees(relay_common::LONG, |seen| seen.asked_for("/sw.js") >= 2);
        if !again {
            let seen = wire.seen();
            let (asked, all) = (seen.asked_for("/sw.js"), seen.asked());
            // First: what is done after it changes what the page says.
            let about = p.about();
            // A browser that takes no touch fails there, and these words must not go with it.
            let helped = catch_unwind(AssertUnwindSafe(|| what_helps(&p, &wire, &url)));
            panic!(
                "{}: the page does not try again, /sw.js was asked for {asked} times\nthe service was asked: {all:?}\n{}{about}",
                b.engine.name(),
                helped.unwrap_or_else(|_| "the browser does not take a touch, or opens no new page\n".into())
            );
        }
        std::fs::write(&style, &right).unwrap();
        p.installed();
        p.route("cut");
        p.reload();
        p.sees(&browser::key("code"));
        assert_eq!(p.errors(), [""; 0]);
    });
}
