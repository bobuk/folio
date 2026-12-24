//! The same instructions and inherited work in `folio result`, its text, the `done` event and
//! the last line of `review`; and they stand after Done.

use super::*;

/// An old thread, and a closed new one with an instruction in each state.
fn full() -> Doc {
    let d = doc_of(&format!("{DOC}{OLD}"));
    d.instruct("Add trains.");
    for more in ["Add planes.\nAnd gliders.", "Move the notes.", "Add boats."] {
        d.ok("reply", &["--to", "t0002", "--instruction", more]);
    }
    assert_eq!(d.report("t0002.2", 1, "Added planes.\nAnd gliders.").code, 0);
    let why = [
        "--to",
        "t0002.3",
        "--activation",
        "1",
        "--not-performed",
        "There is one place.",
    ];
    d.ok("report", &why);
    d.report("t0002.4", 1, "Added boats.");
    d.ok("kind", &["t0002.4", "question"]);
    d.ok("close", &["t0002", "--as", "person"]);
    d
}

const TEXT: &str = "\
remaining instruction t0002.1 1 open goal «no network»: Add trains.
instruction t0002.2 1 completed goal «no network»: Add planes.
    And gliders.
  report completed: Added planes.
        And gliders.
instruction t0002.3 1 not_performed goal «no network»: Move the notes.
  report not_performed: There is one place.
instruction t0002.4 1 withdrawn goal «no network»: Add boats.
  report completed: Added boats.
remaining inherited t0001.3 steps «»: Then name it.
remaining inherited t0001.4 steps «»: And index it.
";

/// What a result says about work, without the rest.
fn work(result: &Value) -> [Value; 2] {
    ["instructions", "inherited"].map(|k| result[k].clone())
}

#[test]
fn every_result_lists_the_same_instructions_and_inherited_work() {
    let d = full();
    let before = work(&d.result());
    let cursor = d.wait(None).1.to_string();
    let mut review = d.review(&["--resume", &cursor]);
    assert_eq!(review.row(), "1 instruction t0002.1 instruction 1 open again");
    d.ok("done", &[]);
    let done = review.event();
    assert_eq!(done["event"], "done");
    let last = review.event();
    assert_eq!(last["event"], "result");
    review.finish();
    let result = d.result();
    assert_eq!(result["state"], "done");
    for (what, r) in [
        ("done", &done["result"]),
        ("review", &last["result"]),
        ("json", &result),
    ] {
        assert_eq!(work(r), before, "{what}");
    }
    let text = d.ok("result", &[]);
    assert!(text.ends_with(TEXT), "{text}");

    let [instructions, inherited] = before;
    let all = instructions.as_array().unwrap();
    let row = |i: &Value| {
        let words = |k: &str| i[k].as_str().unwrap().to_string();
        let report = i["report"]["text"].as_str().map(String::from);
        (
            words("message"),
            words("text"),
            words("state"),
            i["remaining"] == true,
            report,
        )
    };
    let want = |id: &str, text: &str, state: &str, remaining, report: Option<&str>| {
        (
            id.to_string(),
            text.to_string(),
            state.to_string(),
            remaining,
            report.map(String::from),
        )
    };
    assert_eq!(
        all.iter().map(row).collect::<Vec<_>>(),
        [
            want("t0002.1", "Add trains.", "open", true, None),
            want(
                "t0002.2",
                "Add planes.\nAnd gliders.",
                "completed",
                false,
                Some("Added planes.\nAnd gliders.")
            ),
            want(
                "t0002.3",
                "Move the notes.",
                "not_performed",
                false,
                Some("There is one place.")
            ),
            want("t0002.4", "Add boats.", "withdrawn", false, Some("Added boats.")),
        ]
    );
    assert!(all.iter().all(|i| i["thread"] == "t0002" && i["block"] == "goal"));
    let old: Vec<_> = inherited
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (&i["message"], &i["remaining"]))
        .collect();
    let yes = Value::from(true);
    assert_eq!(old, [(&"t0001.3".into(), &yes), (&"t0001.4".into(), &yes)]);
}

#[test]
fn the_result_shows_what_came_of_earlier_activations() {
    let d = doc();
    d.instruct("Add trains.");
    d.report("t0001.1", 1, "Added trains.");
    d.ok("kind", &["t0001.1", "question"]);
    d.ok("kind", &["t0001.1", "instruction"]);
    let text = d.ok("result", &[]);
    let want = "remaining instruction t0001.1 2 open goal «no network»: Add trains.\n  \
                before 1 withdrawn completed: Added trains.\n";
    assert!(text.ends_with(want), "{text}");
    let shown = d.ok("show", &[]);
    assert!(
        shown.contains(
            "q t0001.1 instruction:\n      Add trains.\n      1 withdrawn completed: Added trains.\n      2 open"
        ),
        "{shown}"
    );
}

#[test]
fn nothing_changes_the_result_after_done_until_the_document_is_reopened() {
    let d = full();
    d.ok("done", &[]);
    let (text, result) = (d.text(), d.result());
    let calls: [(&str, &[&str]); 5] = [
        ("report", &["--to", "t0002.1", "--activation", "1", "Added trains."]),
        ("kind", &["t0002.1", "question"]),
        ("kind", &["t0001.3", "instruction"]),
        ("reply", &["--to", "t0001", "--instruction", "One more."]),
        ("working", &["--to", "t0002.1"]),
    ];
    for (command, args) in calls {
        let r = d.run(command, args);
        assert_eq!(r.code, 4, "folio {command} {args:?}: {}", r.err);
    }
    assert_eq!((d.text(), d.result()), (text, result));
    assert_eq!(d.pending(), json("[]"), "after Done the work is in the result");
    d.ok("reopen", &[]);
    assert_eq!(d.report("t0002.1", 1, "Added trains.").code, 0);
    assert_eq!(d.result()["instructions"][0]["state"], "completed");
}

#[test]
fn an_edit_of_something_else_leaves_an_old_file_its_inherited_work() {
    let src = format!("{DOC}{}", OLD.replace("{#t0001.1}", "{#t0001.1 closed}"));
    let d = doc_of(&src);
    let want = d.result()["inherited"].clone();
    assert_eq!(want.as_array().unwrap().len(), 2);
    assert_eq!(d.text(), src, "reading writes nothing");
    d.ok("ask", &["goal", "Why?"]);
    d.ok("working", &["--to", "t0002.1"]);
    d.ok("reopen", &["t0001"]);
    assert_eq!(d.result()["inherited"], want);
    assert_eq!(d.text().matches("kind=").count(), 1, "{}", d.text());
}
