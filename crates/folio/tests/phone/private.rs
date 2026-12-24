//! What is in a document stays between the computer and the browser, and does nothing there.

use std::path::Path;
use std::process::Command;

use blindrelay::pairing::PairingCode;
use folio::host::Paths;
use serde_json::{Value, json};

use crate::browser::{block, field, input, key};
use crate::common::folio;
use crate::service::ran;
use crate::site;
use crate::world::{agent, answer, engines, enter, events, names, read, until, world};

const TITLE: &str = "sentinel-title-kestrel";
const TEXT: &str = "sentinel-text-marmot";
const QUESTION: &str = "sentinel-question-otter";
const DRAFT: &str = "sentinel-draft-stoat";
const ANSWER: &str = "sentinel-answer-badger";
const NAME: &str = "sentinel-file-heron";

/// Everything a document can try, with no word of it a real address.
fn hostile() -> String {
    format!(
        r#"---
folio: 1
title: {TITLE}
---

## Goal {{#goal}}

The {TEXT} sleeps. <script>document.title = "taken"</script> <img src="https://tracker.example/pixel.png" onerror="document.title = 'taken'">

![a picture](https://tracker.example/image.png) ![near](../secret.png) ![mine](file:///etc/hosts)

[web](https://example.com/page) [script](javascript:document.title='taken') [file](file:///etc/hosts)
[near](../other.md) [data](data:text/html,taken) [program](vscode://file/etc/hosts) <https://example.com/auto>

<iframe src="https://tracker.example/frame"></iframe>

<div onclick="document.title='taken'">block of <b>HTML</b></div>

```mermaid
graph TD; A[<img src=https://tracker.example/diagram>] --> B
```

$(touch /tmp/taken) `rm -rf /`

## Store {{#store .decision}}

Where <svg onload="document.title='taken'">?

- [ ] a) <script src="https://tracker.example/a.js"></script> here {{rec}}
- [ ] b) [there](javascript:alert(1))
- own:
"#
    )
}

pub fn a_document_does_nothing() {
    let w = world();
    let doc = w.shared("hostile.md", &hostile());
    engines(|b, size| {
        let p = b.person("reader", size, &w.url);
        enter(&p, &w.code("hostile.md"));
        p.sees_text(&block("goal", ".text"), TEXT);
        // The marks are words, and a picture is its description.
        p.sees_text(&block("goal", ".text"), "<iframe src=");
        p.sees_text(&block("goal", ".image"), "a picture");
        for made in [
            "main img",
            "main script",
            "main iframe",
            "main svg",
            "main object",
            "main form",
            "[onclick]",
            "[onerror]",
        ] {
            assert!(!p.has(made), "{made}");
        }
        let links = p.tell("links", json!({}));
        assert_eq!(
            links,
            json!(["https://example.com/page", "https://example.com/auto"]),
            "only the web can be opened"
        );
        assert_eq!(p.tell("title", json!({})), TITLE);
        // The page asked its own address for everything, and only for its own files.
        let asked = p.asked();
        assert!(asked.len() > 3, "{asked:?}");
        let files = [
            "",
            "app.js",
            "style.css",
            "sw.js",
            "icon.svg",
            "icon-180.png",
            "manifest.webmanifest",
        ];
        let relay = w.url.replace("http://", "WS ws://");
        for a in &asked {
            let own = a
                .strip_prefix(&format!("GET {}", w.url))
                .is_some_and(|f| files.contains(&f));
            assert!(own || a.starts_with(&relay), "{a}");
        }
        assert_eq!(p.errors(), [""; 0]);
    });
    assert_eq!(names(&doc), [""; 0]);
}

pub fn the_service_sees_nothing() {
    let w = world();
    let name = format!("{NAME}.md");
    let text = format!("---\nfolio: 1\ntitle: {TITLE}\n---\n\n## Goal {{#goal}}\n\nThe {TEXT} sleeps.\n");
    let doc = w.shared(&name, &text);
    let mut secrets: Vec<(String, Vec<u8>)> = Vec::new();
    let (mut codes, mut kept) = (Vec::new(), Vec::new());
    let found = std::sync::Mutex::new((&mut codes, &mut kept));
    engines(|b, size| {
        let p = b.person("reader", size, &w.url);
        let code = w.code(&name);
        enter(&p, &code);
        // Online, then with no connection, then again: the queue goes the same way.
        p.installed();
        p.press(&block("goal", &key("ask-block")));
        p.fill(&input("ask:goal"), DRAFT);
        p.written("ask:goal");
        p.route("cut");
        p.offline();
        p.fill(&input("ask:goal"), QUESTION);
        p.press(&field("ask:goal", &key("send")));
        p.waiting(1);
        let all = p.kept();
        p.route("open");
        p.delivered();
        found.lock().unwrap().0.push(code);
        found.lock().unwrap().1.push(all);
        let seen = p.kept();
        assert!(
            !seen.to_string().contains("folio1:"),
            "the code is used once and not kept"
        );
    });
    agent(&doc, answer(1, ANSWER));
    until("both asked", || names(&doc).len() == 2);

    for (name, word) in [
        ("the title", TITLE),
        ("the text", TEXT),
        ("the question", QUESTION),
        ("the draft", DRAFT),
    ] {
        secrets.push((name.into(), word.into()));
    }
    secrets.push(("the answer".into(), ANSWER.into()));
    secrets.push(("the name of the file".into(), NAME.into()));
    let keys = w.computer.share.state().unwrap().keys().unwrap();
    secrets.push(("the key of the computer".into(), keys.private.to_vec()));
    let mut local: Vec<(&str, String)> = Vec::new();
    for code in &codes {
        let c = PairingCode::parse("folio1", code).unwrap();
        secrets.push(("a code".into(), code.trim_start_matches("folio1:").into()));
        secrets.push(("the secret of a code".into(), c.secret.to_vec()));
        local.push(("a code", code.trim_start_matches("folio1:").into()));
    }
    for all in &kept {
        let key: Vec<u8> = serde_json::from_value(all["computers"][0]["priv"].clone()).unwrap();
        assert_eq!(key.len(), 32);
        local.push(("a key", key.iter().map(|b| format!("{b:02x}")).collect()));
        secrets.push(("the key of a browser".into(), key));
        for (what, v) in [
            ("a device", &all["computers"][0]["device"]),
            ("an action", &all["actions"][0]["id"]),
        ] {
            local.push((what, v.as_str().unwrap().into()));
        }
        secrets.push(("an action".into(), all["actions"][0]["id"].as_str().unwrap().into()));
    }

    let mut wire = w.wire.seen();
    assert!(wire.frames > 20, "the watch saw the talk: {} frames", wire.frames);
    assert!(wire.has(b"style.css"), "and the page");
    let log = w.service.log();
    assert!(log.contains("listening on"));
    wire.bytes.extend_from_slice(log.as_bytes());
    let open: Vec<_> = secrets.iter().filter(|(_, s)| wire.has(s)).map(|(n, _)| n).collect();
    assert!(open.is_empty(), "the service can read {open:?}");

    // And nothing of the browsers goes to the document, the agent or the outcome.
    let work = w.computer.at.path();
    let mut told = format!("{}\n{}", read(&doc), serde_json::to_string(&events(&doc)).unwrap());
    for args in [
        &["pending", &name, "--json"][..],
        &["wait", &name, "--timeout", "0", "--json"],
        &["show", &name],
        &["result", &name, "--json"],
    ] {
        told += &folio(&work, args, None).out;
    }
    let paths = Paths::of(&doc);
    for file in [
        paths.base(),
        paths.changes(),
        paths.history(),
        paths.events(),
        paths.status(),
    ] {
        told += &std::fs::read_to_string(file).unwrap_or_default();
    }
    assert!(told.contains(QUESTION) && told.contains(ANSWER) && !told.contains(DRAFT));
    for (what, word) in &local {
        assert!(!told.contains(word), "{what} went into the document or to the agent");
    }
}

/// One client for the computer and the page: the revision of every lock file and of the build.
pub fn the_client_is_the_pinned_one() {
    let about: Value = serde_json::from_slice(&std::fs::read(site::site().join("about.json")).unwrap()).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cargo = std::fs::read_to_string(root.join("Cargo.lock")).unwrap();
    let source = cargo.lines().find(|l| l.contains("bobuk/blindrelay")).unwrap();
    let revision = source.trim_end_matches('"').rsplit('#').next().unwrap();
    assert_eq!(revision.len(), 40);
    assert_eq!(about["blindrelay"], revision);
    let packages: Value = serde_json::from_slice(&std::fs::read(site::web().join("package.json")).unwrap()).unwrap();
    let asked = packages["dependencies"]["blindrelay"].as_str().unwrap();
    assert!(asked.ends_with(&format!("#{revision}")), "{asked}");
    // Each package that the page has in it says under which licence.
    let inside = about["packages"].as_object().unwrap();
    assert!(inside.contains_key("blindrelay") && inside.len() > 5, "{about}");
    for (name, p) in inside {
        let licence = p["license"].as_str().unwrap_or_default();
        assert!(
            [
                "MIT",
                "ISC",
                "Apache-2.0",
                "BSD-3-Clause",
                "(MIT OR Apache-2.0)",
                "MIT OR Apache-2.0"
            ]
            .contains(&licence),
            "{name}: {p}"
        );
    }
}

/// The page's own rules in `web/tests`, and its types.
pub fn the_rules_of_the_page() {
    std::thread::scope(|s| {
        for script in ["check", "test"] {
            s.spawn(move || {
                ran(Command::new("npm")
                    .args(["run", "--silent", script])
                    .current_dir(site::sources()))
            });
        }
    });
}
