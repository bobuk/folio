//! The docs about ordinary Markdown and clean copies say what folio does: the commands of the docs
//! run as they are written, on the path of the document itself, the flags and the keys of the
//! annotations are all named, and nothing of a person is in the new texts and fixtures.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use clap::CommandFactory;
use common::{Sandbox, folio, sandbox};
use folio::cli::Cli;
use serde_json::Value;

const COMMANDS: &str = "docs/commands.md";
const SKILL: &str = "skills/folio/SKILL.md";
const NOTES: &str = "# Storage\n\nWe keep notes in SQLite.\n\n# Sync\n\n- [ ] every hour\n- [ ] by hand\n";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn file(name: &str) -> String {
    std::fs::read_to_string(root().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The part of the file under `heading`, up to the next one of level 2 or 3.
fn section(name: &str, heading: &str) -> String {
    let text = file(name);
    let at = text.find(&format!("\n{heading}\n"));
    let rest = &text[at.unwrap_or_else(|| panic!("{name} has no `{heading}`")) + heading.len() + 2..];
    let end = ["\n## ", "\n### "].iter().filter_map(|h| rest.find(h)).min();
    rest[..end.unwrap_or(rest.len())].to_owned()
}

fn says(name: &str, text: &str, rules: &[&str]) {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for rule in rules {
        assert!(text.contains(rule), "{name} does not say «{rule}»");
    }
}

/// The arguments of folio's command lines in the code of `text`.
fn commands(text: &str) -> Vec<Vec<String>> {
    let code = text.split("```sh\n").skip(1).map(|c| c.split("```").next().unwrap());
    let line = |l: &str| {
        let l = l.strip_prefix("folio ")?;
        let l = l.split(" #").next().unwrap().trim();
        // Quotes hold the words of one argument together.
        let parts = l.split('"').enumerate().flat_map(|(i, part)| match i % 2 {
            1 => vec![part.to_string()],
            _ => part.split_whitespace().map(String::from).collect(),
        });
        Some(parts.collect())
    };
    code.flat_map(|c| c.lines().filter_map(line).collect::<Vec<_>>())
        .collect()
}

fn notes() -> Sandbox {
    let d = sandbox();
    for name in ["notes.md", "plan.md"] {
        std::fs::write(d.path().join(name), NOTES).unwrap();
    }
    d
}

/// Runs the commands of `text` in their order, all but the ones that open a window or follow it.
fn run(d: &Sandbox, name: &str, text: &str) -> usize {
    let all = commands(text);
    let now = all
        .iter()
        .filter(|c| !["open", "review"].contains(&c[0].as_str()))
        .cloned();
    let mut n = 0;
    for c in now {
        let args: Vec<&str> = c.iter().map(String::as_str).collect();
        let r = folio(&d.path(), &args, None);
        assert_eq!(r.code, 0, "{name}: {c:?}: {}", r.err);
        n += 1;
    }
    n
}

#[test]
fn the_commands_of_the_docs_work_on_the_document_itself() {
    let d = notes();
    let ordinary = section(COMMANDS, "## Ordinary Markdown");
    assert_eq!(run(&d, COMMANDS, &ordinary), 5);
    assert_eq!(std::fs::read_to_string(d.path().join("notes.md")).unwrap(), NOTES);
    let shown = folio(&d.path(), &["show", "notes.md", "--json"], None);
    let shown: Value = serde_json::from_str(&shown.out).unwrap();
    assert_eq!(shown["document"]["threads"][0]["state"], "closed");
    for key in shown["ordinary"].as_object().unwrap().keys() {
        assert!(ordinary.contains(&format!("`{key}`")), "no `{key}`");
    }
    assert_eq!(run(&d, COMMANDS, &section(COMMANDS, "## A clean copy")), 2);
    for copy in ["plan.clean.md", "full.md"] {
        assert!(d.path().join(copy).exists(), "{copy}");
    }
}

#[test]
fn the_way_the_skill_shows_works_on_the_path_the_person_gave() {
    let text = section(SKILL, "### Ordinary Markdown that is there already");
    let d = notes();
    // The question of the person that the agent answers there.
    let asked = folio(&d.path(), &["ask", "notes.md", "storage", "Why this one?"], None);
    assert_eq!(asked.code, 0, "{}", asked.err);
    assert!(run(&d, SKILL, &text) >= 2);
    for c in commands(&text) {
        assert_eq!(c[1], "notes.md", "{c:?}: every command has the document's own path");
        Cli::command()
            .try_get_matches_from([vec!["folio".to_string()], c.clone()].concat())
            .unwrap_or_else(|e| panic!("{c:?}: {e}"));
    }
    says(
        SKILL,
        &text,
        &[
            "do not convert it and do not copy it",
            "`revise`, `suggest`, `add` and `remove` are refused (exit 4)",
            "Only the person makes it a decision",
            "folio export notes.md --output notes.clean.md",
            "PATH must be a new file",
        ],
    );
    assert!(folio(&d.path(), &["skill"], None).out.contains(&text), "it is built in");
}

#[test]
fn every_flag_of_export_is_in_the_docs() {
    let cli = Cli::command();
    let export = cli.find_subcommand("export").unwrap();
    let flags = export.get_arguments().filter_map(|a| a.get_long());
    let flags: Vec<String> = flags.filter(|f| *f != "help").map(|f| format!("--{f}")).collect();
    assert_eq!(flags.len(), 3, "{flags:?}");
    for (name, text) in [
        (COMMANDS, section(COMMANDS, "## A clean copy")),
        ("SPEC.md", section("SPEC.md", "### 9.1. A clean copy")),
        ("CHANGELOG.md", section("CHANGELOG.md", "## Unreleased")),
        (SKILL, file(SKILL)),
    ] {
        for flag in &flags {
            // SPEC tells what a copy is, and the command table how the file is named.
            if name != "SPEC.md" || flag != "--output" {
                assert!(text.contains(flag.as_str()), "{name}: no {flag}");
            }
        }
    }
}

#[test]
fn every_key_of_the_annotations_is_in_the_format() {
    let d = notes();
    let doc = d.doc("notes.md");
    folio(&d.path(), &["ask", "notes.md", "storage", "Why?"], None);
    let list = folio::host::annotations::checklists(&doc).unwrap().remove(0);
    folio::host::annotations::agree(&doc, &list, Some(0)).unwrap();
    folio(&d.path(), &["answer", "notes.md", "--to", "t0001.1", "So."], None);
    let done = folio(&d.path(), &["done", "notes.md"], None);
    assert_eq!(done.code, 0, "{}", done.err);
    let kept = std::fs::read_to_string(folio::host::annotations::path(&doc)).unwrap();
    let kept: Value = serde_json::from_str(&kept).unwrap();
    let text = section("docs/format.md", "## Ordinary Markdown");
    let table: String = text.lines().filter(|l| l.starts_with("| `")).collect();
    for key in kept.as_object().unwrap().keys() {
        assert!(table.contains(&format!("`{key}`")), "no `{key}` in {table}");
    }
}

#[test]
fn the_docs_say_the_consent_the_storage_and_the_limits() {
    let spec = section("SPEC.md", "### 3.1. Ordinary Markdown");
    says(
        "SPEC.md",
        &spec,
        &[
            "never changes a byte of it",
            "A list becomes a decision only with the person's consent",
            "each task list of 2 to 6 items",
            "Of several the person chooses one first",
            "a renamed or moved file starts with no annotations",
            "not synced between computers",
        ],
    );
    says(
        "SPEC.md",
        &section("SPEC.md", "## 4. Writes and conflicts"),
        &[
            ".folio/<file name with its extension>.annotations.json",
            "One of another version",
        ],
    );
    says(
        "docs/format.md",
        &section("docs/format.md", "## Ordinary Markdown"),
        &[
            ".folio/plan.markdown.annotations.json",
            "only after the person agreed",
            "a renamed or moved document leaves this file behind",
        ],
    );
    says(
        COMMANDS,
        &section(COMMANDS, "## Ordinary Markdown"),
        &[
            "A renamed or moved file begins with no annotations",
            "does not sync them between computers",
        ],
    );
    says(
        "CHANGELOG.md",
        &section("CHANGELOG.md", "## Unreleased"),
        &["take ordinary Markdown as it is", "Nothing is ever overwritten"],
    );
}

/// What looks like a person's folder, address or key in `text`.
fn private(text: &str) -> Vec<String> {
    let edge = |c: char| c.is_whitespace() || "\"'`<>()[]{},;".contains(c);
    let homes = [["/home", "/"].concat(), ["/Users", "/"].concat(), ["C:", "\\"].concat()];
    let keys = ["sk-", "ghp_", "github_pat_", "xoxb-", "AKIA"];
    let bad = |w: &&str| {
        homes.iter().any(|h| w.contains(h.as_str()))
            || keys.iter().any(|k| w.starts_with(k) && w.len() > k.len() + 8)
            || w.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.'))
    };
    text.split(edge).filter(bad).map(String::from).collect()
}

#[test]
fn nothing_of_a_person_is_in_the_new_texts_and_fixtures() {
    assert_eq!(private("a me@mail.example b").len(), 1, "the check finds an address");
    let mut texts: Vec<(String, String)> = Vec::new();
    for (name, heading) in [
        ("SPEC.md", "### 3.1. Ordinary Markdown"),
        ("SPEC.md", "### 9.1. A clean copy"),
        (COMMANDS, "## Ordinary Markdown"),
        (COMMANDS, "## A clean copy"),
        ("docs/format.md", "## Ordinary Markdown"),
        (SKILL, "### Ordinary Markdown that is there already"),
        ("CHANGELOG.md", "## Unreleased"),
    ] {
        texts.push((format!("{name} {heading}"), section(name, heading)));
    }
    let fixtures = root().join("crates/folio-core/tests/clean");
    let names: BTreeSet<PathBuf> = std::fs::read_dir(fixtures)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert!(names.len() >= 10);
    let tests = [
        "crates/folio/tests/plain_open.rs",
        "crates/folio/tests/plain_annotations.rs",
        "crates/folio/tests/plain_decisions.rs",
        "crates/folio/tests/clean_export.rs",
        "crates/folio-core/tests/plain_markdown.rs",
        "crates/folio-core/tests/clean_export.rs",
        "crates/folio-ui/tests/markdown_actions.rs",
    ];
    for p in names.into_iter().chain(tests.map(|t| root().join(t))) {
        texts.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
    }
    for (name, text) in texts {
        assert_eq!(private(&text), Vec::<String>::new(), "{name}");
    }
}
