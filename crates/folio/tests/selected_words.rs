#![cfg(feature = "window")]
//! A comment on any words (SPEC §7), the whole way: the person drags over the page in folio's
//! window, and the agent reads all the words and where they are with the real command.

mod common;

use std::io::{BufRead, BufReader};
use std::process::Stdio;

use common::window::Win;
use common::{Sandbox, command, folio, sandbox};
use folio::host::Paths;
use folio::window::FileHost;
use folio_ui::Host;
use rune::Key;
use serde_json::{Value, json};

const DOC: &str = "---
folio: 1
title: Notes
---

## Goal {#goal}

Notes stay **on this computer**.

## Steps {#steps}

1. Make a table.
2. Read it first.

q> {#t0001.1}
q> Which table?
a> {#t0001.2 re=t0001.1}
a> One with a row for each note.
";

const ALL: &str = "stay **on this computer**.\n\nSteps\nMake a table";

fn plan() -> Sandbox {
    let d = sandbox();
    std::fs::write(d.path().join("plan.md"), DOC).unwrap();
    d
}

fn over(d: &Sandbox) -> Win {
    Win::of_file(&d.doc("plan.md"), (980.0, 1400.0))
}

fn says(d: &Sandbox, args: &[&str]) -> Value {
    let r = folio(&d.path(), args, None);
    serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("{e}: {} {}", r.out, r.err))
}

/// The comment of these tests, wherever `v` has it.
fn comment(v: &Value) -> &Value {
    fn find(v: &Value) -> Option<&Value> {
        match v {
            Value::Object(o) if o.contains_key("selected") => Some(v),
            Value::Object(o) => o.values().find_map(find),
            Value::Array(a) => a.iter().find_map(find),
            _ => None,
        }
    }
    find(v).unwrap_or_else(|| panic!("no selected words in {v}"))
}

/// The first line of `review --json` that has selected words; the review ends with its reader.
fn first_of_review(d: &Sandbox) -> Value {
    let mut child = command(&d.path())
        .args(["review", "plan.md", "--no-window", "--json"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let line = lines.map(|l| l.unwrap()).find(|l| l.contains("selected"));
    child.kill().unwrap();
    child.wait().unwrap();
    serde_json::from_str(&line.expect("a line with the words")).unwrap()
}

#[test]
fn a_comment_over_two_blocks_reaches_the_agent_whole() {
    let d = plan();
    let mut w = over(&d);
    w.select_over(("md-goal", "stay"), ("md-steps", "Make a table"));
    w.press("selection-comment");
    w.type_text("Is one enough?");
    w.key(Key::Enter, true);

    let selected = json!({ "text": ALL, "blocks": ["goal", "steps"] });
    let is = |v: &Value| {
        assert_eq!(
            (&v["text"], &v["selected"]),
            (&json!("Is one enough?"), &selected),
            "{v}"
        );
    };
    let wait = says(&d, &["wait", "plan.md", "--timeout", "0", "--json"]);
    is(comment(&wait));
    assert_eq!(comment(&wait)["block"], "goal");
    let pending = says(&d, &["pending", "plan.md", "--json"]);
    is(comment(&pending));
    let show = says(&d, &["show", "plan.md", "--json"]);
    is(comment(&show));
    is(comment(&first_of_review(&d)));
    let r = folio(&d.path(), &["wait", "plan.md", "--timeout", "0"], None);
    assert!(
        r.out.contains("selected in goal, steps «stay **on this computer**"),
        "{}",
        r.out
    );

    // The person sees the same after a reopening, and the file reads as it was written.
    drop(w);
    let w = over(&d);
    assert!(
        w.says("quoted-t0002.1").contains("Make a table"),
        "{}",
        w.says("quoted-t0002.1")
    );
    assert!(w.says("quoted-t0002.1").contains("Goal"));
    let card = w.says("thread-t0002");
    assert_eq!(
        card.matches("on this computer").count(),
        1,
        "the quote is there once: {card}"
    );
}

#[test]
fn a_comment_on_words_of_an_answer_is_a_reply_that_names_the_message() {
    let d = plan();
    let mut w = over(&d);
    w.select("msg-t0001.2", "a row", "each note");
    w.press("selection-comment");
    w.type_text("And for a tag?");
    w.key(Key::Enter, true);
    let wait = says(&d, &["wait", "plan.md", "--timeout", "0", "--json"]);
    let last = wait["events"].as_array().unwrap().last().unwrap();
    assert_eq!(
        (&last["thread"], &last["text"]),
        (&json!("t0001"), &json!("And for a tag?"))
    );
    assert_eq!(
        last["selected"],
        json!({ "text": "a row for each note", "of": "t0001.2" })
    );
}

#[test]
fn an_unsent_comment_over_two_blocks_comes_back_with_all_its_words() {
    let d = plan();
    let mut w = over(&d);
    w.select_over(("md-goal", "stay"), ("md-steps", "Make a table"));
    w.press("selection-comment");
    w.type_text("Is one");
    drop(w);
    let kept = FileHost::new(&d.doc("plan.md")).unfinished_selections();
    assert_eq!((kept.len(), kept[0].1.text.as_str()), (1, ALL));
    let mut w = over(&d);
    w.press("kept-open-goal-0");
    w.type_text(" enough?");
    w.key(Key::Enter, true);
    let show = says(&d, &["show", "plan.md", "--json"]);
    let said = comment(&show);
    assert_eq!(
        (&said["text"], &said["selected"]["text"]),
        (&json!("Is one enough?"), &json!(ALL))
    );
    assert!(FileHost::new(&d.doc("plan.md")).unfinished_selections().is_empty());
}

/// Both hold to the block `goal`; the file has the words of each, and an older folio reads it.
#[test]
fn unsent_comments_at_one_place_stay_apart_in_the_file() {
    let d = plan();
    let mut w = over(&d);
    w.select("block-goal", "Goal", "Goal");
    w.press("selection-comment");
    w.type_text("Whose?");
    w.press("ask-goal");
    w.type_text("All of it?");
    drop(w);
    let texts = |d: &Sandbox| {
        let all = FileHost::new(&d.doc("plan.md")).unfinished().unwrap().unwrap();
        let one = |i: folio_ui::Unfinished| (i.place.selected().map(|s| s.text.clone()), i.text);
        all.into_iter().map(one).collect::<Vec<_>>()
    };
    let heading = (Some("Goal".to_owned()), "Whose?".to_owned());
    assert_eq!(texts(&d), [heading.clone(), (None, "All of it?".to_owned())]);
    let file = Paths::of(&d.doc("plan.md")).unfinished();
    let file: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(file["folio_unfinished"], 1);
    let (one, two) = (&file["items"][0], &file["items"][1]);
    assert_eq!(one["place"], two["place"]);
    assert_eq!(
        (&one["selected"]["text"], &two["selected"]),
        (&json!("Goal"), &Value::Null)
    );

    let mut w = over(&d);
    w.press("ask-goal");
    w.press("ask-drop");
    assert_eq!(texts(&d), [heading]);
}
