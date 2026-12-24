//! docs/relay.md: what it says is so.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::computer::computer;
use crate::page::client;
use crate::service::Service;
use crate::talk::{copied, scanned};
use folio::host::share::helper::Link;

const GUIDE: &str = include_str!("../../../../docs/relay.md");

/// The commands in the first block of code that has `word`.
fn commands(word: &str) -> Vec<Vec<&'static str>> {
    let mut blocks = GUIDE
        .split("```sh\n")
        .skip(1)
        .filter_map(|b| Some(b.split_once("```")?.0));
    let block = blocks
        .find(|b| b.contains(word))
        .unwrap_or_else(|| panic!("no example with {word}"));
    block.lines().map(|l| l.split_whitespace().collect()).collect()
}

fn fetched(url: &str) -> String {
    let script = "const r = await fetch(process.argv[1]); console.log(r.status, await r.text())";
    let mut node = Command::new("node");
    crate::service::ran(node.args(["--input-type=module", "-e", script, url]))
}

/// The one command that starts the service, and the three that share a document, word for word: only
/// the port is a free one.
pub fn its_commands_work() {
    let c = computer();
    let dir = c.at.path();
    std::fs::create_dir(dir.join("page")).unwrap();
    std::fs::write(dir.join("page/index.html"), "<h1>A made-up page</h1>").unwrap();
    c.file("plan.md", "apple");

    let start = commands("blindrelay --listen");
    assert_eq!(start.len(), 1, "it is one command");
    assert_eq!(start[0][..3], ["blindrelay", "--listen", "127.0.0.1:7373"]);
    assert!(start[0].contains(&"--app"));
    let args: Vec<String> = start[0][1..].iter().map(|a| a.replace(":7373", ":0")).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let service = Service::start(&dir, &args);
    let root = format!("http://127.0.0.1:{}", service.port);
    assert!(GUIDE.contains("`http://127.0.0.1:7373/` is the page"));
    for path in ["/", "/some/way"] {
        assert_eq!(fetched(&format!("{root}{path}")).trim(), "200 <h1>A made-up page</h1>");
    }

    let share = commands("folio share address");
    let ran: Vec<String> = share
        .iter()
        .map(|line| {
            assert_eq!(line[..2], ["folio", "share"]);
            let args: Vec<String> = line[2..]
                .iter()
                .map(|a| a.replace(":7373", &format!(":{}", service.port)))
                .collect();
            c.ok(&args.iter().map(String::as_str).collect::<Vec<_>>())
        })
        .collect();
    assert_eq!(ran.len(), 3);
    assert_eq!(scanned(&ran[2]), copied(&ran[2]));
    c.linked(Link::Connected);
}

pub fn its_parts() {
    let parts: Vec<&str> = GUIDE.lines().filter_map(|l| l.strip_prefix("## ")).collect();
    let wanted = [
        "What you need",
        "Sharing a document",
        "The helper",
        "What is kept, and where",
        "Trust boundaries",
        "The API for a device",
        "Lost answers and recovery",
        "Gaps",
    ];
    assert_eq!(parts, wanted);
    let part = |name: &str| {
        let from = GUIDE.split_once(&format!("\n## {name}\n")).unwrap().1;
        from.split("\n## ")
            .next()
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    for words in [
        "network addresses",
        "when they talk",
        "how long each one is",
        "a page that was replaced",
    ] {
        assert!(part("Trust boundaries").contains(words), "{words}");
    }
    assert!(part("Sharing a document").contains("five minutes"));
    assert!(part("The helper").contains("`folio share stop` turns the access off first"));
    // Each gap says what it touches and how to see it.
    let gaps = part("Gaps");
    let count = |word: &str| gaps.matches(word).count();
    assert!(gaps.contains(&revision()));
    let all = GUIDE
        .split_once("\n## Gaps\n")
        .unwrap()
        .1
        .lines()
        .filter(|l| l.contains(". **"))
        .count();
    assert!(all > 0);
    assert_eq!([count("*Affects:*"), count("*Folio:*")], [all, all]);
    assert_eq!(count("*See it:*") + count("*See it"), 2 * all);
}

/// The tables have all that the code has, by its own words.
pub fn its_api() {
    let calls = include_str!("../../src/relay/calls.rs");
    let acts = calls
        .split_once("pub enum Act {")
        .unwrap()
        .1
        .split_once("\n}\n")
        .unwrap()
        .0;
    let name = |l: &str| {
        let l = l
            .strip_prefix("    ")
            .filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()))?;
        let mut out = String::new();
        for c in l.split([' ', ',']).next()?.chars() {
            if c.is_uppercase() && !out.is_empty() {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        }
        Some(out)
    };
    let acts: Vec<String> = acts.lines().filter_map(name).collect();
    assert_eq!(acts.len(), 13, "{acts:?}");
    let rows = GUIDE
        .split_once("| `do` | Fields |")
        .unwrap()
        .1
        .split_once("\n\n")
        .unwrap()
        .0;
    let named: Vec<&str> = rows
        .lines()
        .skip(2)
        .flat_map(|r| r.split('|').nth(1).unwrap().split(", "))
        .collect();
    let named: Vec<&str> = named.iter().map(|n| n.trim().trim_matches('`')).collect();
    let sorted = |mut v: Vec<String>| {
        v.sort();
        v
    };
    assert_eq!(sorted(named.iter().map(|n| n.to_string()).collect()), sorted(acts));

    let relay = include_str!("../../src/relay/mod.rs");
    let both = [calls, relay].map(|s| s.split("#[cfg(test)]").next().unwrap()).concat();
    let refused = both.split("Reply::refused(").skip(1).filter_map(|r| {
        let (status, rest) = r.split_once(", \"")?;
        Some((status.trim().parse::<u16>().ok()?, rest.split('"').next()?))
    });
    let table = GUIDE
        .split_once("### Refusals")
        .unwrap()
        .1
        .split_once("\n### ")
        .unwrap()
        .0;
    let mut seen = 0;
    for (status, rule) in refused {
        let row = |l: &&str| l.starts_with(&format!("| {status} |")) && l.contains(&format!("`{rule}`"));
        assert!(table.lines().any(|l| row(&l)), "the guide has no {status} {rule}");
        seen += 1;
    }
    assert!(seen >= 10, "{seen} refusals found in the code");
}

fn toml(text: &str) -> toml::Table {
    text.parse().unwrap()
}

fn revision() -> String {
    let root = toml(include_str!("../../../../Cargo.toml"));
    let dep = &root["workspace"]["dependencies"]["blindrelay"];
    assert_eq!(dep["git"].as_str(), Some("https://github.com/bobuk/blindrelay"));
    let rev = dep["rev"].as_str().expect("an exact revision").to_string();
    assert_eq!(rev.len(), 40);
    for loose in ["branch", "tag", "version", "features"] {
        assert!(dep.get(loose).is_none(), "{loose}");
    }
    rev
}

/// The library, the server, the npm client and the guide are of one revision, and folio has the
/// server part only in its tests.
pub fn one_revision() {
    let rev = revision();
    let lock = toml(include_str!("../../../../Cargo.lock"));
    let packages = lock["package"].as_array().unwrap();
    let locked = packages
        .iter()
        .find(|p| p["name"].as_str() == Some("blindrelay"))
        .unwrap();
    let source = locked["source"].as_str().unwrap();
    assert!(source.ends_with(&format!("?rev={rev}#{rev}")), "{source}");

    // The page of these tests, and the one people build.
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web");
    for at in [client(), page] {
        let json = |f: &str| -> Value { serde_json::from_slice(&std::fs::read(at.join(f)).unwrap()).unwrap() };
        let wanted = format!("github:bobuk/blindrelay#{rev}");
        assert_eq!(json("package.json")["dependencies"]["blindrelay"], wanted);
        let lock = json("package-lock.json");
        assert_eq!(lock["packages"][""]["dependencies"]["blindrelay"], wanted);
        let from = format!("git+https://github.com/bobuk/blindrelay.git#{rev}");
        assert_eq!(lock["packages"]["node_modules/blindrelay"]["resolved"], from);
    }

    let install = &commands("cargo install")[0];
    let after = |flag: &str| install.iter().skip_while(|w| **w != flag).nth(1).copied();
    assert_eq!(after("--rev"), Some(rev.as_str()));
    assert_eq!(install.last(), Some(&"blindrelay-server"));
    let hex = |w: &&str| w.len() == 40 && w.bytes().all(|b| b.is_ascii_hexdigit());
    let named = GUIDE.split(|c: char| !c.is_ascii_alphanumeric()).filter(hex);
    assert!(named.inspect(|r| assert_eq!(*r, rev)).count() >= 3);

    let folio = toml(include_str!("../../Cargo.toml"));
    let features = |table: &str| folio[table]["blindrelay"].get("features").cloned();
    assert_eq!(features("dependencies"), None);
    assert_eq!(
        features("dev-dependencies").unwrap().as_array().unwrap(),
        &["server".into()]
    );
    assert!(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/relay.md")
            .exists()
    );
}
