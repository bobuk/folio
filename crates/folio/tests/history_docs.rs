//! The docs, the skill and the changelog about the history of a block and undo say what folio does:
//! the limit, the file, the events, what is not undone, and what the agent does then. Nothing of a
//! person is in the new texts and fixtures.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use common::folio;
use common::notes::*;
use folio::host::{Event, EventKind, history};
use folio_core::{ActionKind, Cause, Kind, Writer};
use rstest::rstest;
use serde_json::{Value, json};

const FORMAT: &str = "### The history of the blocks";
const COMMANDS: &str = "## Versions, restore and undo";
const SKILL: &str = "### When the person restores or undoes";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn file(name: &str) -> String {
    std::fs::read_to_string(root().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The part of the file under `heading`, up to the next one of its level or a higher one.
fn section(name: &str, heading: &str) -> String {
    let text = file(name);
    let at = text.find(&format!("\n{heading}\n"));
    let rest = &text[at.unwrap_or_else(|| panic!("{name} has no `{heading}`")) + heading.len() + 2..];
    let end = ["\n## ", "\n### "].iter().filter_map(|h| rest.find(h)).min();
    rest[..end.unwrap_or(rest.len())].to_owned()
}

/// Its line breaks as spaces.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn says(name: &str, text: &str, rules: &[&str]) {
    let text = flat(text);
    for rule in rules {
        assert!(text.contains(rule), "{name} does not say «{rule}»");
    }
}

/// The JSON values of the code block after `heading`.
fn example(name: &str, heading: &str) -> Vec<Value> {
    let text = section(name, heading);
    let code = text.split("```json").nth(1).unwrap().split("```").next().unwrap();
    let all = serde_json::Deserializer::from_str(code).into_iter::<Value>();
    all.map(|v| v.unwrap_or_else(|e| panic!("{name}: {e}"))).collect()
}

fn keys(v: &Value) -> Vec<String> {
    v.as_object().unwrap().keys().cloned().collect()
}

/// The word serde writes for a value with no fields, or for one with them.
fn word(v: impl serde::Serialize) -> String {
    match serde_json::to_value(v).unwrap() {
        Value::String(s) => s,
        v => keys(&v).remove(0),
    }
}

const ACTIONS: [ActionKind; 6] = [
    ActionKind::Pick,
    ActionKind::Own,
    ActionKind::Edit,
    ActionKind::Restore,
    ActionKind::Close,
    ActionKind::Accept,
];

#[rstest]
#[case("SPEC.md")]
#[case("docs/format.md")]
#[case("docs/commands.md")]
#[case("CHANGELOG.md")]
fn every_text_has_the_limit_of_the_code(#[case] name: &str) {
    assert_eq!(history::MOST % (1024 * 1024), 0);
    let limit = format!("{} MiB at most", history::MOST / (1024 * 1024));
    let spec = format!("At most {} MiB", history::MOST / (1024 * 1024));
    let text = flat(&file(name));
    assert!(text.contains(&limit) || text.contains(&spec), "{name}");
}

#[test]
fn the_limit_is_said_to_be_of_the_history_alone() {
    says("SPEC.md", &file("SPEC.md"), &["the event log and the status have none"]);
    let format = section("docs/format.md", FORMAT);
    says(
        "docs/format.md",
        &format,
        &[
            "The limit is not of the event log or the status",
            "the oldest ones go, each whole",
        ],
    );
}

#[test]
fn the_file_is_described_as_it_is_written() {
    let n = notes();
    n.revise("goal", "One.", 10);
    n.pick("store", 1, 11);
    let raw = std::fs::read_to_string(n.paths().history()).unwrap();
    let text = section("docs/format.md", FORMAT);
    let mut lines = raw.lines();
    assert!(text.contains(&format!("`{}`", lines.next().unwrap())), "the first line");
    let mut all: BTreeSet<String> = lines.flat_map(|l| keys(&serde_json::from_str(l).unwrap())).collect();
    all.extend(["reasons".into(), "digest".into()]);
    for k in all {
        assert!(text.contains(&format!("`{k}`")), "no `{k}`");
    }
    for w in [Writer::Person, Writer::Agent, Writer::Daemon, Writer::Unknown] {
        assert!(text.contains(&format!("`{}`", word(w))), "{w:?}");
    }
    let (thread, suggestion) = ("t0001".parse().unwrap(), "s0001".parse().unwrap());
    let action = ActionKind::Pick;
    let causes = [
        Cause::First,
        Cause::Written,
        Cause::Edited,
        Cause::Picked,
        Cause::Accepted { thread, suggestion },
        Cause::Restored { version: 1 },
        Cause::Undone { action, event: 1 },
        Cause::Replaced,
        Cause::Late,
        Cause::Found,
    ];
    for c in causes {
        assert!(text.contains(&format!("`{}`", word(&c))), "{c:?}");
    }
}

#[test]
fn the_shown_version_reads_as_one() {
    let n = notes();
    let line = &example("docs/format.md", FORMAT)[0];
    let path = n.paths().history();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, format!("{{\"folio_history\":1}}\n{line}\n")).unwrap();
    let h = history::of_block(&n.file(), "goal", 1767225700);
    assert_eq!((h.damaged, h.unsaved), (0, None));
    let shown = h.versions.iter().find(|v| v.id == 2).unwrap();
    assert_eq!((shown.by, &shown.cause), (Writer::Agent, &Cause::Written));
    assert!(shown.words.is_some() && shown.reasons.len() == 1);
}

#[test]
fn every_field_of_the_events_is_described() {
    let n = notes();
    n.revise("goal", "One.", 10);
    let mut all = n.restore("goal", "Keep every note in one place.", 11).events;
    let a = n.pick("store", 1, 12).action.unwrap();
    n.revise("steps", "Make a folder.", 13);
    all.extend(n.undo(a, 14).unwrap().events);
    let t = n.ask("goal", Some("one place"), 15);
    let s = n.suggest(&t, "one folder", 16);
    let a = n.accept(&s, 17).action.unwrap();
    all.extend(n.undo(a, 18).unwrap().events);
    let text = section("docs/commands.md", COMMANDS);
    let table = text.split("| Field |").nth(1).unwrap().split("\n\n").next().unwrap();
    let written: BTreeSet<String> = all.iter().flat_map(|e| keys(&json!(e))).collect();
    for k in written.iter().filter(|k| !["id", "event", "at"].contains(&k.as_str())) {
        assert!(table.contains(&format!("`{k}`")), "no `{k}`");
    }
    assert!(table.contains("`superseded`"));
    for a in ACTIONS {
        assert!(table.contains(&format!("`{}`", word(a))), "{a:?}");
    }
}

#[test]
fn the_shown_events_are_events() {
    let version = notes().doc().block("goal").unwrap().content_version().to_string();
    let read = |mut v: Value| -> Event {
        v["version"] = json!(version);
        let e: Event = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(json!(e), v, "it has a key an event has not");
        e
    };
    let all: Vec<Event> = example("docs/commands.md", COMMANDS).into_iter().map(read).collect();
    let [undo, restore] = &all[..] else { panic!("{all:?}") };
    assert_eq!((undo.event, undo.action), (EventKind::Undo, Some(ActionKind::Pick)));
    assert!(undo.undoes.is_some() && undo.decides());
    assert_eq!(restore.event, EventKind::Restore);
    assert!(restore.entry.is_some());
}

#[test]
fn the_spec_and_the_skill_list_the_events() {
    for name in ["SPEC.md", "skills/folio/SKILL.md"] {
        let text = flat(&file(name));
        let from = text.split("`rejected`, `closed`, `edited`").nth(1);
        let list = from.unwrap().split("`done`").next().unwrap();
        assert!(list.contains("`restore`, `undo`"), "{name}: {list}");
    }
    let spec = &["`undoes`", "`entry`", "`superseded`", "are not in the log"];
    says("SPEC.md", &file("SPEC.md"), spec);
}

#[test]
fn the_docs_say_what_undo_does_not_do() {
    says(
        "SPEC.md",
        &file("SPEC.md"),
        &[
            "A text field with the focus keeps its own ⌘Z",
            "it starts empty, also when the document is opened again",
            "There is no redo, no way back of the whole document, and a sent message and «Готово» are not undone",
            "An undo is a new change and does not go into it",
            "A confirmation is never restored",
            "that the agent's reader took the event is not a reaction",
        ],
    );
    says(
        "docs/commands.md",
        &file("docs/commands.md"),
        &[
            "| ⌘Z |",
            "Not a sent message and not Done. There is no redo",
            "a window opened again starts with nothing to undo",
            "When the same place was changed again later, nothing is undone",
        ],
    );
    // And so it is: neither a message nor Done is an action.
    let n = notes();
    n.pick("store", 0, 10);
    n.pick("sync", 0, 10);
    let t = n.ask("goal", None, 11);
    let more = n.person(
        Kind::Reply {
            thread: t.clone(),
            text: "And why now?".into(),
            kind: folio_core::MessageKind::Question,
        },
        11,
    );
    n.person(Kind::CloseThread { thread: t }, 11);
    let done = n.person(Kind::Done { at: 12 }, 12);
    assert_eq!((more.action, done.action), (None, None));
}

#[test]
fn the_skill_tells_the_agent_what_to_do_then() {
    let text = section("skills/folio/SKILL.md", SKILL);
    says(
        "skills/folio/SKILL.md",
        &text,
        &[
            "Stop the work you do for the event in `undoes`",
            "Read the document as it is now: `folio show plan.md --json`",
            "acknowledge it, rewrite, and complete it with the `id` of this event",
            "Look at the blocks in `rewrite`, and at those with `depends_on`",
            "Never put back the text they undid or restored over",
        ],
    );
    let never = section("skills/folio/SKILL.md", "## 6. Never");
    says(
        "skills/folio/SKILL.md",
        &never,
        &["Never bring back by yourself a text or a choice"],
    );
    for a in ACTIONS {
        assert!(text.contains(&format!("`{}`", word(a))), "{a:?}");
    }
    let n = notes();
    assert!(
        folio(n.dir(), &["skill"], None).out.contains(&text),
        "it is the one built in"
    );
}

/// The steps of the skill, with the ids of real events.
#[test]
fn the_way_the_skill_shows_works_for_an_undone_choice() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    let old = a.id.to_string();
    n.revise("steps", "Make a folder.", 11);
    let e = n.undo(a, 12).unwrap().events.remove(0);
    let run = |args: &[&str]| folio(n.dir(), args, None);
    let work =
        |id: &str, more: &[&str]| run(&[&["working", "plan.md", "--block", "store", "--event", id], more].concat());
    assert_eq!(work(&old, &["--complete"]).code, 5, "the old work is over");
    let shown: Value = serde_json::from_str(&run(&["show", "plan.md", "--json"]).out).unwrap();
    let base = shown["versions"]["steps"].as_str().unwrap();
    let id = e.id.to_string();
    assert_eq!(work(&id, &["--rewrite", &e.rewrite[0]]).code, 0);
    let r = run(&["revise", "plan.md", "steps", "--base", base, "Make a table."]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(work(&id, &["--complete"]).code, 0);
    assert!(n.marked().is_empty());
}

#[test]
fn the_changelog_has_it_under_the_next_release() {
    let next = section("CHANGELOG.md", "## Unreleased");
    says(
        "CHANGELOG.md",
        &next,
        &[
            "Every block has a history",
            "⌘Z in the window",
            "`restore` and `undo`",
            "`Host::{history,",
        ],
    );
}

fn files_in(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        match path.is_dir() {
            true => files_in(&path, out),
            false => out.push(path),
        }
    }
}

/// What looks like a person's folder, address or key in `text`.
fn private(text: &str) -> Vec<String> {
    let edge = |c: char| c.is_whitespace() || "\"'`<>()[]{},;".contains(c);
    let folder = |w: &str| {
        [["/ho", "me/"], ["/Us", "ers/"], ["C:\\Us", "ers\\"]]
            .iter()
            .any(|p| w.contains(&p.concat()))
    };
    let address = |w: &str| {
        w.split_once('@').is_some_and(|(who, at)| {
            who.ends_with(|c: char| c.is_ascii_alphanumeric()) && at.split_once('.').is_some_and(|(_, d)| !d.is_empty())
        })
    };
    let key = |w: &str| {
        let known = [
            ["gh", "p_"],
            ["sk", "-ant-"],
            ["AK", "IA"],
            ["xo", "xb-"],
            ["-----BE", "GIN"],
        ];
        known.iter().any(|p| w.starts_with(&p.concat()))
    };
    let found = text.split(edge).filter(|w| folder(w) || address(w) || key(w));
    found.map(str::to_owned).collect()
}

#[test]
fn the_new_texts_and_fixtures_have_nothing_of_a_person() {
    let mail = ["someone", "example.org"].join("@");
    let home = ["", "home", "someone", "plan.md"].join("/");
    assert_eq!(private(&format!("write to {mail} about \"{home}\"")), [mail, home]);
    let mut all = vec![
        section("docs/format.md", FORMAT),
        section("docs/commands.md", COMMANDS),
        section("skills/folio/SKILL.md", SKILL),
        section("CHANGELOG.md", "## Unreleased"),
        file("SPEC.md"),
        NOTES.to_owned(),
    ];
    let mut files = Vec::new();
    for dir in [
        "crates/folio/tests/block_history",
        "crates/folio-ui/tests/history_window",
    ] {
        files_in(&root().join(dir), &mut files);
    }
    let one = [
        "crates/folio/tests/block_history.rs",
        "crates/folio/tests/history_events.rs",
        "crates/folio/tests/history_docs.rs",
        "crates/folio/tests/common/notes.rs",
        "crates/folio-ui/tests/history_window.rs",
        "crates/folio-ui/src/texts/history.rs",
    ];
    files.extend(one.map(|f| root().join(f)));
    all.extend(files.iter().map(|f| std::fs::read_to_string(f).unwrap()));
    for text in all {
        let found = private(&text);
        assert!(
            found.is_empty(),
            "{found:?} in {}",
            text.lines().next().unwrap_or_default()
        );
    }
}
