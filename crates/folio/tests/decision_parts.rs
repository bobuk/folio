//! Questions on the parts of a decision, through the real binary and a real file in the test's
//! own folder: what the agent reads about them (`pending`, `wait`, `review`), the answer in the
//! same thread, and what a change of the file between two writers does.

mod common;
#[cfg(feature = "window")]
#[path = "decision_parts/window.rs"]
mod window;

use common::{Run, folio};
use rstest::rstest;
use serde_json::Value;
use tempfile::TempDir;

const PLAN: &str = "---
folio: 1
---

## Store {#store .decision by=agent}

Where do *notes* live?

- [x] a) SQLite: **notes** in one file {rec}
- [ ] b) Files, a file for a note
  - notes stay readable
- [ ] c) Paper notes
- own:

Copying notes is easy.
";

fn plan(src: &str) -> TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("plan.md"), src).unwrap();
    d
}

fn run(d: &TempDir, args: &[&str]) -> Run {
    let r = folio(d.path(), args, None);
    assert_eq!(r.code, 0, "{args:?}: {}", r.err);
    r
}

fn source(d: &TempDir) -> String {
    std::fs::read_to_string(d.path().join("plan.md")).unwrap()
}

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_else(|e| panic!("{e}: {s}"))
}

/// Asks about `quote` in a part; `at` is `part` or `part option`.
fn ask(d: &TempDir, at: &str, quote: &str) -> Run {
    let mut args = vec!["ask", "plan.md", "store"];
    let (part, option) = at.split_once(' ').map_or((at, None), |(p, o)| (p, Some(o)));
    args.extend(["--part", part]);
    args.extend(option.iter().flat_map(|o| ["--option", o]));
    args.extend(["--quote", quote, "why?"]);
    folio(d.path(), &args, None)
}

#[rstest]
#[case("question", "notes", None, "Where do *notes* live?")]
#[case("option_label a", "a", Some("o0001"), "a")]
#[case("option_text a", "notes", Some("o0001"), "SQLite: **notes** in one file")]
#[case(
    "option_text b",
    "notes",
    Some("o0001"),
    "Files, a file for a note\n- notes stay readable"
)]
#[case("option_text 3", "notes", Some("o0001"), "Paper notes")]
#[case("own", "notes", None, "Both kinds of notes")]
#[case("reason", "notes", None, "Copying notes is easy.")]
fn the_agent_reads_the_part_its_option_and_its_text_and_answers_in_the_thread(
    #[case] at: &str,
    #[case] quote: &str,
    #[case] option: Option<&str>,
    #[case] text: &str,
) {
    let d = plan(PLAN);
    if at == "own" {
        run(&d, &["pick", "plan.md", "store", "--own", "Both kinds of notes"]);
    }
    let r = ask(&d, at, quote);
    assert_eq!(r.code, 0, "{}", r.err);
    let part = at.split(' ').next().unwrap();
    let pending = json(&run(&d, &["pending", "plan.md", "--json"]).out);
    let waited = json(&run(&d, &["wait", "plan.md", "--json", "--timeout", "0"]).out);
    let event = waited["events"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(event["event"], "question");
    for v in [&pending[0], &event] {
        assert_eq!(v["part"], part, "{v}");
        assert_eq!(v["option"].as_str(), option, "{v}");
        assert_eq!((&v["quote"], &v["part_text"]), (&quote.into(), &text.into()), "{v}");
    }
    assert_eq!(pending[0]["anchor"]["state"], "resolved");
    let line = run(&d, &["pending", "plan.md"]).out;
    let named = option.map_or(part.to_string(), |o| format!("{part} {o}"));
    assert_eq!(line, format!("t0001.1 in store {named} «{quote}»: why?\n"));

    run(&d, &["answer", "plan.md", "--to", "t0001.1", "because"]);
    run(&d, &["reply", "plan.md", "--to", "t0001", "and then?"]);
    let next = json(&run(&d, &["wait", "plan.md", "--since", "1", "--json", "--timeout", "0"]).out);
    let reply = next["events"].as_array().unwrap().last().unwrap();
    assert_eq!(
        (&reply["event"], &reply["message"]),
        (&"reply".into(), &"t0001.3".into())
    );
    assert_eq!((&reply["part"], &reply["part_text"]), (&part.into(), &text.into()));
    let shown = json(&run(&d, &["show", "plan.md", "--json"]).out);
    assert_eq!(shown["document"]["threads"].as_array().unwrap().len(), 1);
    assert_eq!(shown["document"]["threads"][0]["messages"].as_array().unwrap().len(), 3);
    assert_eq!(run(&d, &["check", "plan.md"]).out, "");
}

#[test]
fn an_instruction_on_a_part_names_it_until_it_is_done_and_in_the_result() {
    let d = plan(PLAN);
    let part = ["--part", "option_text", "--option", "b", "--quote", "readable"];
    let order = ["--instruction", "Say how they are named."];
    run(&d, &[&["ask", "plan.md", "store"][..], &part, &order].concat());
    let of_part = |v: &Value| (v["part"].clone(), v["option"].clone(), v["quote"].clone());
    let want = ("option_text".into(), "o0001".into(), "readable".into());
    let pending = json(&run(&d, &["pending", "plan.md", "--json"]).out);
    assert_eq!(
        (of_part(&pending[0]), &pending[0]["kind"]),
        (want.clone(), &"instruction".into())
    );
    assert_eq!(
        pending[0]["part_text"],
        "Files, a file for a note\n- notes stay readable"
    );
    let waited = json(&run(&d, &["wait", "plan.md", "--json", "--timeout", "0"]).out);
    let event = &waited["events"][0];
    assert_eq!((of_part(event), &event["event"]), (want, &"instruction".into()));
    run(
        &d,
        &[
            "report",
            "plan.md",
            "--to",
            "t0001.1",
            "--activation",
            "1",
            "By their date.",
        ],
    );
    let result = json(&run(&d, &["result", "plan.md", "--json"]).out);
    let done = &result["instructions"][0];
    assert_eq!(
        done["part"],
        serde_json::json!({"kind": "option_text", "option": "o0001"})
    );
    assert_eq!(
        (&done["state"], &done["remaining"]),
        (&"completed".into(), &false.into())
    );
}

#[test]
fn a_question_is_no_edit_of_the_decision() {
    let d = plan(PLAN);
    assert_eq!(ask(&d, "option_text b", "readable").code, 0);
    let log = std::fs::read_to_string(d.path().join(".folio/plan.events")).unwrap();
    let kinds: Vec<Value> = log.lines().map(|l| json(l)["event"].clone()).collect();
    assert_eq!(kinds, ["question"]);
    let asked = source(&d);
    let without = asked.replace(" {#o0001}", "");
    assert!(without.starts_with(PLAN), "{asked}");
}

#[test]
fn the_id_names_the_option_after_a_rewrite_in_another_order() {
    let d = plan(PLAN);
    assert_eq!(ask(&d, "option_text b", "readable").code, 0);
    let shown = json(&run(&d, &["show", "plan.md", "--json"]).out);
    let base = shown["versions"]["store"].as_str().unwrap();
    let body = "Where?\n\n- [ ] x) Files {#o0001}\n\n  Still readable by hand.\n- [ ] y) Paper\n- own:";
    run(&d, &["revise", "plan.md", "store", "--base", base, body]);
    let p = json(&run(&d, &["pending", "plan.md", "--json"]).out);
    assert_eq!(
        (&p[0]["option"], &p[0]["anchor"]["state"]),
        (&"o0001".into(), &"resolved".into())
    );
    assert_eq!(p[0]["part_text"], "Files\n\nStill readable by hand.");
    run(
        &d,
        &[
            "ask",
            "plan.md",
            "store",
            "--part",
            "option_label",
            "--option",
            "o0001",
            "--quote",
            "x",
            "?",
        ],
    );
}

#[rstest]
#[case("option_text", "notes", 2)]
#[case("question a", "notes", 2)]
#[case("label a", "a", 2)]
#[case("option_text z", "notes", 3)]
#[case("option_text b", "SQLite", 3)]
#[case("own", "notes", 3)]
#[case("option_text b", "file", 4)]
fn words_that_are_not_in_the_part_once_are_refused(#[case] at: &str, #[case] quote: &str, #[case] code: i32) {
    let d = plan(&PLAN.replace("Files, a file", "Files, file by file"));
    let r = ask(&d, at, quote);
    assert_eq!(r.code, code, "{}", r.err);
    assert!(!source(&d).contains("q>"));
}

/// The window read the file, then a plain editor changed it, then the question came.
#[rstest]
#[case::the_option_went(|s: &str| s.replace("- [ ] c) Paper notes\n", "- [ ] d) Glass notes\n"), "part.option")]
#[case::the_words_went(|s: &str| s.replace("Copying notes", "Copying them"), "part.moved")]
fn a_change_in_the_file_before_the_question_refuses_it(#[case] edit: fn(&str) -> String, #[case] rule: &str) {
    use folio::host;
    use folio_core::{CharRange, Kind, Op, PartKind, PartRange};
    let d = plan(PLAN);
    let file = d.path().join("plan.md");
    // folio wrote the file once, so an older version of it is there to merge with.
    host::replace(&file, PLAN).unwrap();
    let seen = host::read(&file).unwrap().doc;
    let decision = seen.blocks[0].content.decision().unwrap();
    let words = match rule {
        "part.option" => PartRange::of_option(decision, PartKind::OptionText, 2, CharRange { start: 6, end: 11 }),
        _ => PartRange::new(decision, PartKind::Reason, CharRange { start: 8, end: 13 }),
    };
    let changed = edit(PLAN);
    assert_ne!(changed, PLAN);
    std::fs::write(&file, &changed).unwrap();
    let ask = Op::person(Kind::AskPart {
        thread: None,
        block: "store".into(),
        words: words.unwrap(),
        text: "why?".into(),
        kind: Default::default(),
    });
    match host::apply(&file, ask, 1_000) {
        Err(host::HostError::Core(e)) => assert_eq!(e.rule(), rule),
        other => panic!("not refused: {other:?}"),
    }
    assert_eq!(source(&d), changed);
}

/// The Markdown example of a document: the first fenced block of the format's page, or the file.
fn documented(name: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let text = std::fs::read_to_string(root.join(name)).unwrap();
    match text.split_once("```markdown\n") {
        Some((_, rest)) => rest.split_once("```").unwrap().0.to_string(),
        None => text,
    }
}

#[rstest]
#[case("example.md", "t0003", "file per note")]
#[case("format.md", "t0002", "one per note")]
fn the_documented_examples_open_with_their_part_and_take_an_answer(
    #[case] name: &str,
    #[case] thread: &str,
    #[case] quote: &str,
) {
    let src = documented(name);
    let d = plan(&src);
    assert_eq!(run(&d, &["check", "plan.md"]).out, "", "{name}");
    assert_eq!(source(&d), src);
    run(&d, &["reply", "plan.md", "--to", thread, "And on a phone?"]);
    let pending = json(&run(&d, &["pending", "plan.md", "--json"]).out);
    let mine: Vec<&Value> = pending
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["thread"] == thread)
        .collect();
    let last = mine.last().unwrap();
    assert_eq!(
        (&last["part"], &last["option"]),
        (&"option_text".into(), &"o0001".into())
    );
    assert_eq!(
        (&last["quote"], &last["anchor"]["state"]),
        (&quote.into(), &"resolved".into())
    );
    let to = last["message"].as_str().unwrap();
    run(&d, &["answer", "plan.md", "--to", to, "The same."]);
    assert!(source(&d).contains(&format!("re={to}")));
}
