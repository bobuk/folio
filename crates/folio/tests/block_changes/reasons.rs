//! Why the agent changed a block: only what it says itself, true in the document, and kept until
//! the person has read the change.

use folio_core::Reason;
use serde_json::{Value, json};

use super::*;

impl Plan {
    fn because(&self, block: &str, text: &str, why: &[&str]) -> Run {
        let base = self.version(block);
        let mut args = vec!["revise", "plan.md", block, "--base", &base];
        args.extend(why);
        args.push(text);
        self.try_run(&args)
    }

    fn reasons(&self) -> Vec<Reason> {
        self.changes().into_iter().flat_map(|c| c.reasons).collect()
    }
}

fn plan() -> Plan {
    let p = Plan::new(PLAN);
    p.run(&["--as", "person", "pick", "plan.md", "store", "b"]);
    p.run(&["ask", "plan.md", "later", "--instruction", "Put search first."]);
    p.run(&["ask", "plan.md", "goal", "Why?"]);
    p
}

#[test]
fn each_reason_is_kept_once_over_edits_and_restarts() {
    let p = plan();
    let decision = ["--reason-decision", "store", "--reason-choice", "b"];
    let steps = [
        ("Write files.", vec!["--reason", "  Files need\n no writer. "]),
        ("Write one file.", decision.to_vec()),
        ("Write one file per note.", vec!["--reason", "Files need no writer."]),
        (
            "Search, then write.",
            [&decision[..], &["--reason-message", "t0001.1"]].concat(),
        ),
        ("Search, then write files.", vec![]),
    ];
    for (text, why) in &steps {
        let r = p.because("steps", text, why);
        assert_eq!(r.code, 0, "{}", r.err);
    }
    // Each command above was a process of its own; this is what is on the disk.
    let kept = std::fs::read_to_string(p.beside("plan.md.changes.json")).unwrap();
    let kept: Value = serde_json::from_str(&kept).unwrap();
    assert_eq!(
        kept["items"][0]["reasons"],
        json!([
            {"text": "Files need no writer."},
            {"decision": {"block": "store", "choice": {"option": "b"}}},
            {"instruction": "t0001.1"},
        ])
    );
    let store = Reason::Decision {
        block: "store".into(),
        option: None,
        choice: Choice::Option("b".into()),
    };
    assert_eq!(p.reasons()[1], store);
    assert!(!p.text().contains("no writer"), "the document has no reasons");
}

#[test]
fn an_added_and_a_removed_block_have_reasons_too() {
    let p = plan();
    p.run(&["add", "plan.md", "risks", "--reason", "You asked for risks.", "None."]);
    let base = p.version("steps");
    p.run(&[
        "remove",
        "plan.md",
        "steps",
        "--base",
        &base,
        "--reason",
        "Files need no steps.",
    ]);
    let texts = ["Files need no steps.", "You asked for risks."].map(|t| Reason::Text(t.into()));
    assert_eq!(p.reasons(), texts);
}

#[test]
fn an_own_answer_is_a_reason_by_its_words() {
    let p = plan();
    p.run(&["pick", "plan.md", "store", "--own", "On paper."]);
    let own = ["--reason-decision", "store", "--reason-choice", "own"];
    assert_eq!(p.because("steps", "Buy paper.", &own).code, 0);
    let kept = Reason::Decision {
        block: "store".into(),
        option: None,
        choice: Choice::Own("On paper.".into()),
    };
    assert_eq!(p.reasons(), [kept]);
}

#[test]
fn a_change_with_no_reason_given_has_none() {
    let p = plan();
    // It depends on the decision chosen a moment ago, and an instruction is open.
    p.revise("steps", "Write files.");
    assert!(p.reasons().is_empty());
}

#[rstest]
#[case::a_choice_that_is_not_the_answer(&["--reason-decision", "store", "--reason-choice", "a"], 5, "not the answer")]
#[case::no_such_option(&["--reason-decision", "store", "--reason-choice", "z"], 3, "no option z")]
#[case::no_own_answer(&["--reason-decision", "store", "--reason-choice", "own"], 3, "no option own")]
#[case::a_text_block(&["--reason-decision", "goal", "--reason-choice", "a"], 4, "not a decision")]
#[case::no_choice_named(&["--reason-decision", "store"], 2, "--reason-choice")]
#[case::a_question(&["--reason-message", "t0002.1"], 4, "not an instruction")]
#[case::no_such_message(&["--reason-message", "t0009.1"], 3, "t0009.1")]
#[case::no_words(&["--reason", " "], 2, "characters")]
fn a_reason_that_is_not_true_refuses_the_change(#[case] why: &[&str], #[case] code: i32, #[case] says: &str) {
    let p = plan();
    let text = p.text();
    let r = p.because("steps", "Write files.", why);
    assert_eq!(r.code, code, "{}", r.err);
    assert!(r.err.contains(says), "{}", r.err);
    assert_eq!(p.text(), text);
    assert!(p.changes().is_empty());
}

#[test]
fn a_long_reason_or_one_of_the_person_is_bad_usage() {
    let p = plan();
    let long = "a".repeat(changes::LONGEST + 1);
    assert_eq!(p.because("steps", "Write files.", &["--reason", &long]).code, 2);
    let person = [
        "--as", "person", "add", "plan.md", "mine", "--reason", "Mine.", "Words.",
    ];
    assert_eq!(p.try_run(&person).code, 2);
}

#[test]
fn reasons_go_when_the_block_reads_as_before() {
    let p = plan();
    let was = words(Some(&Passage::of(p.document().block("steps").unwrap())));
    assert_eq!(p.because("steps", "Write files.", &["--reason", "Files."]).code, 0);
    p.revise("steps", &was);
    p.revise("steps", "Write one file.");
    assert!(p.reasons().is_empty());
}
