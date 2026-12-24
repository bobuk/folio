//! The docs, the skill and the changelog say what the list, `folio new` and the move of old
//! files do: each claim is held against the command itself.

mod common;

use std::path::Path;

use clap::Parser;
use common::{folio, names, sandbox};
use folio::cli::{Cli, Command};
use folio::host::home::Platform;
use folio::host::store::{Record, Service};
use folio::host::{Home, Paths};
use serde_json::Value;

fn file(name: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The text with every run of spaces and line breaks as one space.
fn flat(name: &str) -> String {
    file(name).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The code blocks of a kind.
fn code(text: &str, kind: &str) -> Vec<String> {
    let start = format!("```{kind}\n");
    text.split(&start)
        .skip(1)
        .map(|b| b.split("```").next().unwrap().to_string())
        .collect()
}

const DOCS: [&str; 5] = [
    "SPEC.md",
    "docs/commands.md",
    "docs/format.md",
    "CHANGELOG.md",
    "skills/folio/SKILL.md",
];

#[test]
fn the_json_in_the_docs_is_the_json_of_the_command() {
    let d = sandbox();
    let body = "## Store {#store .decision waits=scope}\n\nWhere?\n\n- [ ] a) Here\n- [ ] b) There\n- own:\n";
    let r = folio(&d.path(), &["new", "--title", "Offline mode", "--stdin"], Some(body));
    assert_eq!(
        folio(&d.path(), &["wait", r.out.trim(), "--timeout", "0"], None).code,
        0
    );
    // The very command of the docs.
    let docs = file("docs/commands.md");
    let shell = code(&docs, "sh");
    let line = shell
        .iter()
        .find_map(|b| b.lines().find(|l| l.starts_with("folio list")))
        .unwrap();
    let args: Vec<&str> = line.split(' ').skip(1).collect();
    let real: Value = serde_json::from_str(&folio(&d.path(), &args, None).out).unwrap();
    let shown: Value = serde_json::from_str(&code(&docs, "json")[0]).unwrap();
    let (real, shown) = (real[0].as_object().unwrap(), shown[0].as_object().unwrap());
    let kinds = |o: &serde_json::Map<String, Value>| -> Vec<(String, std::mem::Discriminant<Value>)> {
        o.iter().map(|(k, v)| (k.clone(), std::mem::discriminant(v))).collect()
    };
    assert_eq!(kinds(real), kinds(shown), "{real:#?}");
    for key in ["title", "done", "waiting", "listening", "missing", "problem"] {
        assert_eq!(real[key], shown[key], "{key}");
    }
    assert!(real["path"].as_str().unwrap().ends_with("/offline-mode.md"));
    for key in real.keys() {
        assert!(
            docs.contains(&format!("`{key}`")) || ["path", "title", "done"].contains(&key.as_str()),
            "{key}"
        );
    }
}

#[test]
fn the_skills_first_steps_work_with_the_printed_path() {
    let d = sandbox();
    std::fs::create_dir_all(d.path().join(".git")).unwrap();
    let first = &code(folio::agent::SKILL, "sh")[0];
    let (line, rest) = first.split_once(" <<'EOF'\n").unwrap();
    let body = rest.split("\nEOF").next().unwrap();
    let cli = Cli::try_parse_from(line.replace("\"Short title\"", "Short_title").split(' ')).unwrap();
    assert!(matches!(
        cli.command,
        Some(Command::New {
            file: None,
            stdin: true,
            ..
        })
    ));
    let r = folio(&d.path(), &["new", "--title", "Short title", "--stdin"], Some(body));
    let path = r.out.trim_end();
    assert!(path.ends_with("/.folio/short-title.md") && folio::agent::SKILL.contains("/.folio/short-title.md"));
    // Every command after it takes that path.
    assert_eq!(
        folio(&d.path(), &["check", path], None).code,
        0,
        "the example has errors"
    );
    assert_eq!(folio(&d.path(), &["pick", path, "store", "a"], None).code, 0);
    let named = folio::agent::SKILL
        .lines()
        .filter(|l| l.contains("folio ") && l.contains("plan.md"));
    assert_eq!(named.count(), 0, "an example names a file folio did not print");
    assert!(folio::agent::SKILL.matches("<file>").count() > 12);
}

#[test]
fn the_places_in_the_docs_are_the_places_of_the_files() {
    let d = sandbox();
    let dir = d.home_dir();
    let place = |platform, xdg: Option<&Path>| {
        let state = Home::new(&dir, xdg, platform).unwrap().state().to_path_buf();
        state.strip_prefix(&dir).unwrap().display().to_string()
    };
    let mac = format!("~/{}/", place(Platform::Mac, None));
    let linux = format!("~/{}/", place(Platform::Unix, None));
    let xdg = place(Platform::Unix, Some(&dir.join("XDG"))).replace("XDG", "$XDG_STATE_HOME") + "/";
    for name in ["SPEC.md", "docs/format.md", "CHANGELOG.md"] {
        let text = flat(name);
        for p in [&mac, &linux, &xdg] {
            assert!(text.contains(p.as_str()), "{name} does not name {p}");
        }
    }
    // Each file of a state is described, and nothing else is there.
    let doc = d.doc("plan.md");
    assert_eq!(folio(&d.path(), &["new", "plan.md", "## A {#a}\n\nx"], None).code, 0);
    folio(&d.path(), &["ask", "plan.md", "a", "why?"], None);
    folio(&d.path(), &["wait", "plan.md"], None);
    let format = file("docs/format.md");
    let service = Service::ALL.map(|s| s.name().to_string());
    for f in names(doc.state()).into_iter().chain(service) {
        assert!(format.contains(&format!("`{f}`")), "docs/format.md does not name `{f}`");
    }
    assert!(doc.state().to_str().unwrap().contains("/documents/") && format.contains("folio/documents/<key>/"));
    assert_eq!(Record::read(&doc).path, doc.to_str().unwrap());
    // The names of 0.1.0, as the move looks for them.
    let old = Paths::adjacent(&doc);
    for p in Service::ALL.map(|s| old.place(s)).into_iter().chain([old.lock()]) {
        let name = p.strip_prefix(d.path()).unwrap().to_str().unwrap();
        assert!(
            format.contains(&format!("`{name}`")),
            "docs/format.md does not name `{name}`"
        );
    }
}

#[test]
fn the_docs_name_the_commands_and_say_when_old_files_stay() {
    for name in ["SPEC.md", "CHANGELOG.md"] {
        let text = flat(name);
        assert!(
            text.contains("folio list [--group open|recent|done] [--search TEXT] [--json]"),
            "{name}"
        );
        assert!(text.contains("`Host::") && text.contains("run_list"), "{name}");
    }
    let table = file("docs/commands.md");
    for row in [
        "| `folio` |",
        "| `folio list [--group open\\|recent\\|done] [--search TEXT] [--json]` |",
        "| `folio new [FILE] [--title T] [--force] [BODY\\|-] [--stdin]` |",
    ] {
        assert!(table.contains(row), "no row {row}");
    }
    for name in ["SPEC.md", "docs/format.md", "CHANGELOG.md"] {
        let text = flat(name).to_lowercase();
        for claim in ["two minutes", "no older folio", "0.1.0"] {
            assert!(text.contains(claim), "{name} does not say `{claim}`");
        }
    }
    // The changelog keeps what 0.1.0 did.
    for name in DOCS.into_iter().chain(["SECURITY.md"]).filter(|n| *n != "CHANGELOG.md") {
        let text = flat(name);
        for gone in [
            "adds `.folio/` to the repository's",
            "git-ignored by `folio new`",
            "Next to `plan.md` folio keeps",
            "should stay out of the repository",
            "folio keeps this in `.folio/`",
            "of each block in `.folio/`",
        ] {
            assert!(!text.contains(gone), "{name} still says `{gone}`");
        }
    }
}

#[test]
fn the_examples_have_only_common_paths_and_no_address() {
    for name in DOCS {
        for l in file(name).lines() {
            let words = l.split(|c: char| c.is_whitespace() || "`\"()".contains(c));
            for w in words.filter(|w| w.starts_with('/') && w.matches('/').count() > 1) {
                let common = [
                    "/work/",
                    "/skills/",
                    "/private/",
                    "/Library/",
                    "/opt/acme/",
                    "//server/",
                ]
                .iter()
                .any(|p| w.starts_with(p));
                assert!(common, "{name}: a path of somebody: {w}");
            }
            // A dot inside the host, not the one that ends the sentence.
            let host = |b: &str| b.trim_end_matches(|c: char| !c.is_alphanumeric()).contains('.');
            let address = |w: &str| w.split_once('@').is_some_and(|(a, b)| !a.is_empty() && host(b));
            assert!(!l.split_whitespace().any(address), "{name}: {l}");
        }
    }
}
