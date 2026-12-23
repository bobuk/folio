//! Rules of decisions: picks, confirmation, depends_on → rewrite (CM decisions 45, 157).

mod common;

use common::*;
use folio_core::*;
use rstest::rstest;

fn store(d: &Document) -> &Decision {
    d.block("store").unwrap().content.decision().unwrap()
}

#[rstest]
#[case(Policy::standalone())]
#[case(Policy::cm())]
fn picking_an_option_puts_its_text_in_and_marks_dependents(#[case] policy: Policy) {
    let c = apply(&written(None, &policy), pick("store", 1), &policy).unwrap();
    let d = &c.document;
    assert_eq!(d.block("store").unwrap().text(), "Drafts live in files.");
    assert!(d.block("p1").unwrap().rewrite);
    assert_eq!(c.marked_rewrite, ["p1"]);
    assert!(c.text_changed);
    assert_eq!(d.readiness(&policy).rewriting, ["p1"]);
}

#[test]
fn confirming_the_same_choice_changes_no_text_and_marks_nothing() {
    let policy = Policy::cm();
    let c = apply(&written(Some(WaitReason::Scope), &policy), pick("store", 0), &policy).unwrap();
    assert!(!c.text_changed);
    assert!(c.marked_rewrite.is_empty());
    assert_eq!(c.touched, ["store"]);
    assert!(store(&c.document).confirmed());
    assert!(c.document.readiness(&policy).ready());
}

#[test]
fn an_own_answer_replaces_the_option_and_marks_dependents() {
    let policy = Policy::cm();
    let own = Op::person(Kind::Own {
        block: "store".into(),
        text: "In SQLite, ops in a log.".into(),
        base: None,
    });
    let d = ok(&written(Some(WaitReason::Irreversible), &policy), own, &policy);
    assert_eq!(d.block("store").unwrap().text(), "In SQLite, ops in a log.");
    assert_eq!(store(&d).chosen, Some(0), "the option it replaced stays");
    assert!(d.block("p1").unwrap().rewrite);
    assert!(d.readiness(&policy).waiting.is_empty());
}

#[test]
fn a_decision_that_waits_holds_until_the_person_decides() {
    let policy = Policy::standalone();
    let d = written(Some(WaitReason::Irreversible), &policy);
    assert_eq!(d.readiness(&policy).waiting, ["store"]);
    let d = ok(&d, pick("store", 0), &policy);
    assert!(d.readiness(&policy).waiting.is_empty());
}

#[test]
fn recommended_alone_never_counts_as_a_choice() {
    let policy = Policy::standalone();
    let mut block = decision("q", None);
    if let Content::Decision(d) = &mut block.content {
        d.chosen = None;
    }
    let d = ok(
        &written(None, &policy),
        Op::agent(Kind::Add { after: None, block }),
        &policy,
    );
    assert_eq!(d.readiness(&policy).waiting, ["q"]);
}

#[test]
fn an_agent_cannot_state_the_persons_choice_standalone() {
    let mut block = decision("q", Some(WaitReason::Scope));
    if let Content::Decision(d) = &mut block.content {
        d.decided_by = Author::Person;
    }
    let add = Op::agent(Kind::Add { after: None, block });
    let doc = written(None, &Policy::standalone());
    assert_eq!(
        apply(&doc, add.clone(), &Policy::standalone()).unwrap_err().rule(),
        "decision.person_only"
    );
    // CM's Analyst sends whole decisions; CM took `decided_by = person` as it is.
    let d = ok(&doc, add, &Policy::cm());
    assert!(d.readiness(&Policy::cm()).waiting.is_empty());
}

#[test]
fn a_changed_question_voids_the_persons_confirmation() {
    let policy = Policy::standalone();
    let d = ok(&written(Some(WaitReason::Scope), &policy), pick("store", 1), &policy);
    let mut changed = store(&d).clone();
    changed.options[1].text = "Drafts live in plain files.".into();
    let revise = |content: Decision, d: &Document| {
        Op::agent(Kind::Revise {
            block: "store".into(),
            base: version(d, "store"),
            content: Content::Decision(content),
            depends_on: None,
            heading: None,
        })
    };
    let mut reason = store(&d).clone();
    reason.reason = "files are easy to read".into();
    let kept = ok(&d, revise(reason, &d), &policy);
    assert!(kept.readiness(&policy).waiting.is_empty(), "a new reason keeps it");
    let voided = ok(&d, revise(changed, &d), &policy);
    assert_eq!(voided.readiness(&policy).waiting, ["store"]);
}

#[test]
fn an_agent_pick_never_overrides_the_person() {
    let policy = Policy::standalone();
    let agent_pick = Op::agent(Kind::Pick {
        block: "store".into(),
        option: 0,
        base: None,
    });
    let d = written(Some(WaitReason::Scope), &policy);
    let by_agent = ok(&d, agent_pick.clone(), &policy);
    assert_eq!(store(&by_agent).decided_by, Author::Agent);
    assert_eq!(
        by_agent.readiness(&policy).waiting,
        ["store"],
        "the agent's pick does not confirm"
    );
    let d = ok(&d, pick("store", 1), &policy);
    assert_eq!(
        apply(&d, agent_pick, &policy).unwrap_err().rule(),
        "decision.person_decided"
    );
}

#[test]
fn a_pick_on_a_stale_base_is_refused() {
    let policy = Policy::standalone();
    let d = written(None, &policy);
    let base = version(&d, "store");
    let d = ok(&d, pick("store", 1), &policy);
    let late = Op::person(Kind::Pick {
        block: "store".into(),
        option: 0,
        base: Some(base),
    });
    assert_eq!(
        apply(&d, late, &policy).unwrap_err().exit_code(),
        ExitCode::PreconditionFailed
    );
}

#[rstest]
#[case(pick("p1", 0), "pick.text")]
#[case(pick("store", 2), "pick.option")]
#[case(Op::person(Kind::Own { block: "p1".into(), text: "x".into(), base: None }), "own.text")]
fn picks_and_own_answers_are_for_decisions(#[case] op: Op, #[case] rule: &str) {
    let policy = Policy::cm();
    assert_eq!(apply(&written(None, &policy), op, &policy).unwrap_err().rule(), rule);
}

#[test]
fn settling_a_choice_takes_the_rewrite_mark_and_nothing_else() {
    let policy = Policy::standalone();
    let settle = |by: fn(Kind) -> Op, decision: &str, block: &str| {
        by(Kind::Settle {
            decision: decision.into(),
            blocks: vec![block.into()],
        })
    };
    let marked = ok(&written(None, &policy), pick("store", 1), &policy);
    let c = apply(&marked, settle(Op::agent, "store", "p1"), &policy).unwrap();
    let mut want = marked.block("p1").unwrap().clone();
    assert!(std::mem::take(&mut want.rewrite));
    assert_eq!(c.document.block("p1").unwrap(), &want);
    assert!(!c.text_changed && c.touched.is_empty());
    assert!(
        apply(&c.document, settle(Op::agent, "store", "p1"), &policy)
            .unwrap()
            .noop
    );
    let refused = |op| apply(&marked, op, &policy).unwrap_err().rule();
    assert_eq!(refused(settle(Op::person, "store", "p1")), "rights");
    assert_eq!(refused(settle(Op::agent, "store", "goal")), "settle.unrelated");
    assert_eq!(refused(settle(Op::agent, "p1", "p1")), "settle.text");
}
