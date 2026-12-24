//! The repository is public: the files of the page have made-up data only, and stay short.

use std::path::Path;

use crate::{file, root, section};

const LINES: usize = 600;

/// The files of the page, its tests, its example and its guide, by their names from the root.
fn all() -> Vec<String> {
    let mut out: Vec<String> = [
        "docs/phone.md",
        "docs/relay.md",
        "crates/folio/examples/folio_phone.rs",
        "crates/folio/examples/folio_phone.md",
        "crates/folio/tests/phone.rs",
        "crates/folio/tests/phone_docs.rs",
        "crates/folio/tests/relay_transport/guide.rs",
        "crates/folio/tests/relay_common/mod.rs",
        "crates/folio/src/host/share.rs",
        "crates/folio/src/host/actions.rs",
    ]
    .map(String::from)
    .into();
    for dir in [
        "web",
        "crates/folio/tests/phone",
        "crates/folio/tests/phone_docs",
        "crates/folio/src/relay",
    ] {
        let before = out.len();
        walk(dir, &mut out);
        assert!(out.len() > before, "{dir}");
    }
    out
}

fn walk(dir: &str, out: &mut Vec<String>) {
    for e in std::fs::read_dir(root().join(dir)).unwrap().map(Result::unwrap) {
        let name = e.file_name().into_string().unwrap();
        let path = format!("{dir}/{name}");
        match e.file_type().unwrap().is_dir() {
            true if ["node_modules", "dist"].contains(&name.as_str()) => {}
            true => walk(&path, out),
            false => out.push(path),
        }
    }
}

/// An address of mail: letters, the sign, and a name with a dot and letters after it. The names
/// kept for examples are nobody's.
fn mail(word: &str) -> bool {
    word.match_indices('@').any(|(at, _)| {
        let before = word[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_alphanumeric());
        let host: String = word[at + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || ".-".contains(*c))
            .collect();
        let end = host.trim_end_matches('.').rsplit_once('.').map(|(_, e)| e.to_string());
        before && end.is_some_and(|e| e != "example" && e.len() > 1 && e.chars().all(|c| c.is_ascii_alphabetic()))
    })
}

/// What looks like a folder, an address, a secret or a network of somebody.
fn private(text: &str) -> Vec<String> {
    let edge = |c: char| c.is_whitespace() || "\"'`<>()[]{},;|".contains(c);
    // In parts, so that this file does not find itself.
    let homes = [
        ["/ho", "me/"].concat(),
        ["/Us", "ers/"].concat(),
        ["C:", "\\Us"].concat(),
        ["/ro", "ot/"].concat(),
    ];
    let keys = [
        ["s", "k-"],
        ["gh", "p_"],
        ["github", "_pat_"],
        ["xo", "xb-"],
        ["AK", "IA"],
        ["folio", "1:"],
    ]
    .map(|k| k.concat());
    let nets = [
        ["192", ".168."].concat(),
        ["100", ".64."].concat(),
        [".ts", ".net"].concat(),
        [".lo", "cal:"].concat(),
    ];
    let bad = |w: &&str| {
        homes.iter().chain(&nets).any(|h| w.contains(h.as_str()))
            || keys.iter().any(|k| w.starts_with(k.as_str()) && w.len() > k.len() + 12)
            || mail(w)
    };
    let mut out: Vec<String> = text.split(edge).filter(bad).map(String::from).collect();
    out.extend(
        text.contains(&["PRIVATE", " KEY-----"].concat())
            .then(|| "a private key".into()),
    );
    out
}

/// The hosts of the addresses in `text` that are nobody's example.
fn strange_hosts(text: &str) -> Vec<String> {
    let known = ["127.0.0.1", "localhost", "github.com", "docs.rs", "www.w3.org"];
    let hosts = text.split("://").skip(1).filter_map(|rest| {
        let host: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || ".-".contains(*c))
            .collect();
        (host.contains('.')).then_some(host)
    });
    let made_up = |h: &str| {
        ["example", "example.com", "example.org"]
            .iter()
            .any(|e| h == *e || h.ends_with(&format!(".{e}")))
    };
    hosts.filter(|h| !known.contains(&h.as_str()) && !made_up(h)).collect()
}

fn too_long(name: &str, text: &str) -> bool {
    let source = [".rs", ".ts", ".mjs", ".css", ".html"]
        .iter()
        .any(|e| name.ends_with(e));
    source && text.lines().count() >= LINES
}

pub fn the_files() {
    let all = all();
    assert!(all.len() > 50, "{all:?}");
    for name in &all {
        let Ok(text) = String::from_utf8(std::fs::read(root().join(name)).unwrap()) else {
            assert!(name.ends_with(".png"), "{name} is no text");
            continue;
        };
        assert_eq!(private(&text), Vec::<String>::new(), "{name}");
        // Packages come from where their lock file says.
        if !Path::new(name).ends_with("package-lock.json") {
            assert_eq!(strange_hosts(&text), Vec::<String>::new(), "{name}");
        }
        assert!(!too_long(name, &text), "{name} has {LINES} lines or more");
    }
    for (name, heading) in [("SPEC.md", "### 10.1. The page"), ("CHANGELOG.md", "## Unreleased")] {
        assert_eq!(private(&section(&file(name), heading)), Vec::<String>::new(), "{name}");
    }
}

pub fn it_finds_them() {
    let home = ["/ho", "me/ada/plan.md"].concat();
    for bad in [
        home.as_str(),
        &["file:///Us", "ers/ada/x"].concat(),
        &["ada.l", "@", "mail.dev"].concat(),
        &["gh", "p_", "0123456789abcdef0123"].concat(),
        &["s", "k-", "live-0123456789abcdef"].concat(),
        &["folio", "1:", "AAAABBBBCCCCDDDDEEEE"].concat(),
        &["ws://192", ".168.1.20:7373"].concat(),
        &["-----BEGIN PRIVATE", " KEY-----"].concat(),
    ] {
        assert_eq!(private(&format!("words `{bad}` words")).len(), 1, "{bad}");
    }
    for good in [
        "https://packages.example.org/@types/mdast/-/mdast-4.0.4.tgz",
        "esbuild@0.28.1",
        "a @human",
        "folio1:…",
    ] {
        assert_eq!(private(good), Vec::<String>::new());
    }
    assert_eq!(
        strange_hosts(&["https:", "//relay.somebody.dev/ wss://relay.example.org"].concat()),
        ["relay.somebody.dev"]
    );
    assert!(too_long("a.ts", &"x\n".repeat(LINES)) && !too_long("a.ts", &"x\n".repeat(LINES - 1)));
    assert!(!too_long("a-lock.json", &"x\n".repeat(LINES)));
}
