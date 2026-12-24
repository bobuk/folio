//! What must be said, and that it agrees with the code.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::{file, root, section};

const GUIDE: &str = "docs/phone.md";

fn says(name: &str, text: &str, rules: &[&str]) {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for rule in rules {
        assert!(text.contains(rule), "{name} does not say «{rule}»");
    }
}

pub fn the_design() {
    let text = section(&file("SPEC.md"), "### 10.1. The page");
    says(
        "SPEC.md",
        &text,
        &[
            "Readiness, the model, the anchors and the queue of the agent are folio's",
            "each written and on the disk before the page says so",
            "After every connection the rights come first",
            "A new choice is a new act",
            "it never becomes the whole block",
            "`done.decisions`",
            "before anything is sent",
            "A copy with no connection cannot be erased from afar",
            "Whoever serves the page is trusted",
        ],
    );
    says(
        "docs/relay.md",
        &file("docs/relay.md"),
        &[
            "[a page](phone.md)",
            "`decisions` of `done` are the versions of *all* decisions",
            "| `reopen` | none |",
        ],
    );
}

pub fn the_guide() {
    let guide = file(GUIDE);
    let parts: Vec<&str> = guide.lines().filter_map(|l| l.strip_prefix("## ")).collect();
    let listed = guide.lines().filter_map(|l| l.strip_prefix("- [")?.split_once("](#"));
    let listed: Vec<&str> = listed.map(|(name, _)| name).collect();
    assert_eq!(parts, listed, "its list of parts");
    for (part, rules) in [
        (
            "Serving it",
            &["a host name of its own", "TLS", "Nothing in blindrelay changes"][..],
        ),
        (
            "Connecting a phone",
            &["once, for five minutes", "You can close the window", "home screen"],
        ),
        (
            "With no connection",
            &[
                "what this browser may still open, before anything else",
                "in the order you did it",
            ],
        ),
        (
            "When the document changed meanwhile",
            &["choose again", "never becomes a question about the whole block"],
        ),
        (
            "Taking the access away",
            &["Nobody can erase a copy from afar", "before it sends anything"],
        ),
        (
            "Whom you trust",
            &[
                "whoever serves the page can change it",
                "not encrypted by the page",
                "no script of it runs",
            ],
        ),
    ] {
        says(GUIDE, &section(&guide, &format!("## {part}")), rules);
    }
}

/// Each call and each act in the sources of the page is in the API, and is one the page is
/// described with; no other function of a device came in unnoticed.
pub fn the_calls() {
    let types = file("web/src/types.ts");
    let ops = types.split_once("export type Op =").expect("the acts of the page").1;
    let ops = ops.split_once(";\n\n").unwrap().0;
    let acts: BTreeSet<&str> = ops
        .split("do: '")
        .skip(1)
        .map(|o| o.split('\'').next().unwrap())
        .collect();
    let wanted = ["ask", "ask_part", "done", "own", "pick", "reply"];
    assert_eq!(
        acts,
        BTreeSet::from(wanted),
        "SPEC §10.1 and docs/phone.md name what the page offers"
    );
    let api = section(&file("docs/relay.md"), "## The API for a device");
    for act in wanted {
        assert!(api.contains(&format!("`{act}`")), "{act}");
    }
    let sync = file("web/src/sync.ts");
    for (call, there) in [
        ("GET /documents`", "'GET', '/documents')"),
        ("GET /documents/{id}`", "'GET', at)"),
        ("GET /documents/{id}/changes`", "'GET', `/documents/${doc}/changes`"),
        ("POST /documents/{id}/actions`", "'POST', `${at}/actions`"),
        (
            "GET /documents/{id}/actions/{action}`",
            "'GET', `${at}/actions/${a.id}`",
        ),
    ] {
        assert!(api.contains(call), "docs/relay.md: {call}");
        assert!(sync.contains(there), "web/src/sync.ts: {there}");
    }
    assert_eq!(
        sync.matches("link.call(").count(),
        7,
        "a new call belongs into this test and the docs"
    );
    let calls = ["app.ts", "document.ts", "pairing.ts", "store.ts"].map(|f| file(&format!("web/src/{f}")));
    assert!(!calls.concat().contains("link.call("));
}

pub fn one_revision() {
    let cargo: toml::Table = file("Cargo.toml").parse().unwrap();
    let rev = cargo["workspace"]["dependencies"]["blindrelay"]["rev"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(rev.len(), 40);
    let json = |name: &str| -> Value { serde_json::from_str(&file(name)).unwrap() };
    let wanted = format!("github:bobuk/blindrelay#{rev}");
    assert_eq!(json("web/package.json")["dependencies"]["blindrelay"], wanted);
    let lock = json("web/package-lock.json");
    assert_eq!(lock["packages"][""]["dependencies"]["blindrelay"], wanted);
    let from = format!("git+https://github.com/bobuk/blindrelay.git#{rev}");
    assert_eq!(lock["packages"]["node_modules/blindrelay"]["resolved"], from);
    for name in [GUIDE, "docs/relay.md"] {
        let text = file(name);
        let hex = |w: &&str| w.len() == 40 && w.bytes().all(|b| b.is_ascii_hexdigit());
        let named: Vec<&str> = text.split(|c: char| !c.is_ascii_alphanumeric()).filter(hex).collect();
        assert!(
            !named.is_empty() && named.iter().all(|r| *r == rev),
            "{name}: {named:?}"
        );
    }
}

pub fn the_changelog() {
    let text = section(&file("CHANGELOG.md"), "## Unreleased");
    says(
        "CHANGELOG.md",
        &text,
        &[
            "[docs/phone.md](docs/phone.md)",
            "The page works with no connection",
            "erases its copy, input and queue",
            "--example folio_phone",
        ],
    );
    assert!(!text.contains("no page for the device"), "there is one now");
}

/// The address of a heading on GitHub.
fn anchor(heading: &str) -> String {
    let kept = heading.trim().to_lowercase();
    let kept = kept.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c));
    kept.map(|c| if c == ' ' { '-' } else { c }).collect()
}

fn broken(name: &str, text: &str) -> Vec<String> {
    let here = root().join(name);
    let mut out = Vec::new();
    let linked = text.split("](").skip(1).map(|l| l.split(')').next().unwrap());
    let shown = text.split("src=\"").skip(1).map(|l| l.split('"').next().unwrap());
    for to in linked.chain(shown).filter(|l| !l.contains("://")) {
        let (path, part) = to.split_once('#').unwrap_or((to, ""));
        let at = if path.is_empty() {
            here.clone()
        } else {
            here.parent().unwrap().join(path)
        };
        let there = at.exists()
            && (part.is_empty()
                || std::fs::read_to_string(&at)
                    .unwrap()
                    .lines()
                    .any(|l| l.starts_with('#') && anchor(l.trim_start_matches('#')) == part));
        if !there {
            out.push(to.to_string());
        }
    }
    out
}

pub fn links() {
    for name in [GUIDE, "docs/relay.md"] {
        let text = file(name);
        assert!(text.matches("](").count() > 5);
        assert_eq!(broken(name, &text), [""; 0], "{name}");
    }
    let section = section(&file("SPEC.md"), "### 10.1. The page");
    assert_eq!(broken("SPEC.md", &section), [""; 0]);
    let wrong = "[a](gone.md) [b](#no-such-part) [c](relay.md#gaps) [d](relay.md#nothing) <img src=\"no.png\">";
    assert_eq!(
        broken(GUIDE, wrong),
        ["gone.md", "#no-such-part", "relay.md#nothing", "no.png"]
    );
}
