//! A list of boxes in ordinary Markdown becomes a decision only when the person says so
//! (SPEC §3.1): before that, and after a «no», it is text for the window, the commands and the agent.

mod common;

use common::{Sandbox, folio, names, sandbox, tree};
use folio::host::{self, annotations};
use rstest::rstest;
use serde_json::{Value, json};

fn list(marks: &str) -> String {
    let items = marks.chars().enumerate();
    let items = items.map(|(i, m)| format!("- [{m}] option {}\n", i + 1));
    format!("# Fruit\n\nWhich one?\n\n{}", items.collect::<String>())
}

fn setup(text: &str) -> Sandbox {
    let d = sandbox();
    std::fs::write(d.path().join("plan.md"), text).unwrap();
    d
}

fn json_of(d: &Sandbox, args: &[&str]) -> Value {
    let r = folio(&d.path(), args, None);
    assert_eq!(r.code, 0, "{args:?}: {}", r.err);
    serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("{e}: {}", r.out))
}

fn show(d: &Sandbox) -> Value {
    json_of(d, &["show", "plan.md", "--json"])
}

fn offered(d: &Sandbox) -> usize {
    show(d)["ordinary"]["checklists"].as_array().unwrap().len()
}

/// The events of the agent, all of them.
fn events(d: &Sandbox) -> Vec<Value> {
    let v = json_of(d, &["wait", "plan.md", "--since", "0", "--timeout", "0", "--json"]);
    v["events"].as_array().unwrap().clone()
}

/// The decision of the file, as `show --json` has it.
fn decision(d: &Sandbox) -> Value {
    let v = show(d);
    let blocks = v["document"]["blocks"].as_array().unwrap();
    let mut all = blocks.iter().filter(|b| b["content"]["kind"] == "decision");
    all.next().cloned().unwrap_or(Value::Null)
}

fn agree(d: &Sandbox, pick: Option<usize>) -> host::Result<()> {
    let file = d.doc("plan.md");
    let list = annotations::checklists(&file).unwrap().remove(0);
    annotations::agree(&file, &list, pick)
}

#[rstest]
#[case::one(" ", 0)]
#[case::two("  ", 1)]
#[case::six("x     ", 1)]
#[case::seven("       ", 0)]
fn a_list_of_two_to_six_boxes_is_offered(#[case] marks: &str, #[case] count: usize) {
    assert_eq!(offered(&setup(&list(marks))), count);
}

#[rstest]
#[case::fenced("# A\n\n```md\n- [ ] a\n- [ ] b\n```\n")]
#[case::fenced_with_tildes("# A\n\n~~~\n- [ ] a\n- [ ] b\n~~~\n")]
#[case::indented("# A\n\ntext\n\n    - [ ] a\n    - [ ] b\n")]
#[case::with_no_boxes("# A\n\n- a\n- b\n")]
#[case::with_boxes_at_some("# A\n\n- [ ] a\n- b\n")]
fn code_and_other_lists_are_not_offered(#[case] text: &str) {
    assert_eq!(offered(&setup(text)), 0);
}

#[test]
fn before_consent_a_list_holds_nothing_and_the_agent_hears_nothing() {
    let d = setup(&list("  "));
    let v = show(&d);
    assert_eq!((&v["ready"], &v["readiness"]["waiting"]), (&json!(true), &json!([])));
    assert_eq!(v["pending"], json!([]));
    assert!(events(&d).is_empty());
    let pick = folio(&d.path(), &["pick", "plan.md", "fruit", "1"], None);
    assert_ne!(pick.code, 0, "text has nothing to pick");
    assert_eq!(names(&d.path()), ["plan.md"]);
}

#[test]
fn one_mark_is_the_choice_and_stays_after_a_restart() {
    let d = setup(&list(" x "));
    agree(&d, None).unwrap();
    let b = decision(&d);
    assert_eq!(b["content"]["chosen"], 1);
    assert_eq!(b["content"]["decided_by"], "person");
    let all = events(&d);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!((&all[0]["event"], &all[0]["block"]), (&json!("pick"), &b["id"]));
    assert_eq!(offered(&d), 0);
    assert_eq!(std::fs::read_to_string(d.path().join("plan.md")).unwrap(), list(" x "));
    // The next choice is in the annotations alone, and the mark in the file is not read again.
    let id = b["id"].as_str().unwrap();
    assert_eq!(
        folio(&d.path(), &["--as", "person", "pick", "plan.md", id, "3"], None).code,
        0
    );
    assert_eq!(decision(&d)["content"]["chosen"], 2);
    assert_eq!(events(&d).len(), 2);
    let own = ["--as", "person", "pick", "plan.md", id, "--own", "none of them"];
    assert_eq!(folio(&d.path(), &own, None).code, 0);
    assert_eq!(decision(&d)["content"]["own"], "none of them");
    assert_eq!(std::fs::read_to_string(d.path().join("plan.md")).unwrap(), list(" x "));
}

#[test]
fn with_no_mark_the_decision_waits_for_the_person() {
    let d = setup(&list("  "));
    agree(&d, None).unwrap();
    let v = show(&d);
    assert_eq!(v["ready"], false);
    assert_eq!(v["readiness"]["waiting"], json!([decision(&d)["id"]]));
    assert_eq!(decision(&d)["content"]["chosen"], json!(null));
    assert!(events(&d).is_empty(), "no choice yet");
    assert_eq!(folio(&d.path(), &["done", "plan.md"], None).code, 4);
}

#[test]
fn a_choice_made_on_an_older_version_is_refused() {
    let d = setup(&list("  "));
    agree(&d, None).unwrap();
    let id = decision(&d)["id"].as_str().unwrap().to_string();
    let base = show(&d)["versions"][&id].as_str().unwrap().to_string();
    let pick = |option: &str| {
        let args = ["--as", "person", "pick", "plan.md", &id, option, "--base", &base];
        folio(&d.path(), &args, None).code
    };
    assert_eq!(pick("1"), 0);
    assert_eq!(pick("2"), 5);
    assert_eq!(decision(&d)["content"]["chosen"], 0);
    assert_eq!(events(&d).len(), 1);
}

#[test]
fn several_marks_need_one_choice() {
    let d = setup(&list("xx "));
    let before = tree(&d.path());
    let err = agree(&d, None).unwrap_err();
    assert_eq!(err.exit_code(), 4, "{err}");
    assert_eq!(tree(&d.path()), before);
    agree(&d, Some(1)).unwrap();
    assert_eq!(decision(&d)["content"]["chosen"], 1);
}

#[test]
fn a_consent_that_cannot_be_written_leaves_text() {
    let d = setup(&list("x "));
    std::fs::write(d.path().join(".folio"), "mine").unwrap();
    assert_eq!(agree(&d, None).unwrap_err().exit_code(), 1);
    assert_eq!(decision(&d), Value::Null);
    assert_eq!(offered(&d), 1);
    assert!(events(&d).is_empty());
}

#[rstest]
#[case::missing("# Fruit\n\nWhich one?\n", false)]
#[case::ambiguous(
    "# Fruit\n\nA.\n\n- [ ] option 1\n- [x] option 2\n\nB.\n\n- [ ] option 1\n- [x] option 2\n",
    true
)]
fn a_choice_whose_list_is_not_certain_is_kept(#[case] edited: &str, #[case] ambiguous: bool) {
    let d = setup(&list(" x"));
    agree(&d, None).unwrap();
    std::fs::write(d.path().join("plan.md"), edited).unwrap();
    let lost = show(&d)["ordinary"]["lost_choices"].clone();
    assert_eq!(lost.as_array().unwrap().len(), 1);
    assert_eq!(
        (&lost[0]["chosen"], &lost[0]["ambiguous"]),
        (&json!(1), &json!(ambiguous))
    );
    assert_eq!(decision(&d), Value::Null);
    // Something else is said, then the list comes back.
    assert_eq!(folio(&d.path(), &["ask", "plan.md", "fruit", "why?"], None).code, 0);
    std::fs::write(d.path().join("plan.md"), list(" x")).unwrap();
    assert_eq!(decision(&d)["content"]["chosen"], 1);
    assert_eq!(show(&d)["ordinary"]["lost_choices"], json!([]));
}

#[cfg(feature = "window")]
mod window {
    use super::common::window::Win;
    use super::*;

    const SIZE: (f32, f32) = (1100.0, 1200.0);

    fn open(d: &Sandbox) -> Win {
        Win::of_file(&d.doc("plan.md"), SIZE)
    }

    #[test]
    fn a_no_in_the_window_leaves_nothing() {
        let d = setup(&list("x "));
        let before = tree(&d.path());
        let mut w = open(&d);
        w.press("decide-fruit-0");
        assert!(w.says("decide-options").contains("[x] option 1"));
        assert_eq!(tree(&d.path()), before, "asking writes nothing");
        w.press("decide-cancel");
        // It leaves the page with a motion.
        w.frames(60);
        assert!(!w.has("decide-panel") && w.has("decide-fruit-0"));
        assert_eq!(tree(&d.path()), before);
        assert!(events(&d).is_empty());
        assert_eq!(show(&d)["ready"], true);
    }

    #[test]
    fn a_choice_in_the_window_reaches_the_agent_and_the_next_window() {
        let d = setup(&list("xx "));
        let mut w = open(&d);
        w.press("decide-fruit-0");
        w.press("decide-option-1");
        w.press("decide-agree");
        w.frames(60);
        assert!(!w.has("decide-panel"));
        let id = decision(&d)["id"].as_str().unwrap().to_string();
        assert!(w.has(&format!("decision-{id}")));
        assert_eq!(decision(&d)["content"]["chosen"], 1);
        assert_eq!(events(&d)[0]["event"], "pick");
        drop(w);
        // A command, then a window that opens again.
        assert_eq!(
            folio(&d.path(), &["--as", "person", "pick", "plan.md", &id, "3"], None).code,
            0
        );
        let w = open(&d);
        assert!(w.has(&format!("who-{id}")), "the person chose");
        assert_eq!(std::fs::read_to_string(d.path().join("plan.md")).unwrap(), list("xx "));
    }

    #[test]
    fn a_consent_that_cannot_be_saved_stays_a_question() {
        let d = setup(&list("x "));
        std::fs::write(d.path().join(".folio"), "mine").unwrap();
        let mut w = open(&d);
        w.press("decide-fruit-0");
        w.press("decide-agree");
        assert!(w.says("decide-error").contains("nothing is saved"));
        assert_eq!(decision(&d), Value::Null);
    }
}
