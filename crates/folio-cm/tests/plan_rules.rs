//! CM's draft_plan_tests.rs on folio-core: which ops keep the one planned Ticket.

mod common;

use common::*;
use folio_cm::CmDraft;
use folio_cm::wire::*;
use serde_json::{Value, json};

fn ticket(title: &str, size: &str) -> Value {
    json!({"title": title, "text": "## Criteria\n\n- it works", "size": size, "checks": ["cargo test"]})
}

fn plan(tickets: Vec<Value>) -> Value {
    json!({"tickets": tickets, "deploy": false})
}

fn one() -> Value {
    plan(vec![ticket("Store", "normal")])
}

fn planned() -> CmDraft {
    let mut d = CmDraft::new(1);
    let mut store = decision("store", Some(WaitReason::Scope));
    store.depends_on.clear();
    let blocks = vec![store, text("how", Section::HowToCheck, "A test reads it back.", &[])];
    d.apply_analyst(&AnalystOp::Write {
        tldr: Tldr::default(),
        blocks,
    })
    .unwrap();
    d.apply_analyst(&AnalystOp::Plan { plan: one() }).unwrap();
    assert_eq!(d.plan, Some(one()));
    d
}

#[test]
fn a_draft_keeps_only_one_ticket_that_is_not_large() {
    let mut d = CmDraft::new(1);
    for bad in [
        plan(vec![ticket("A", "normal"), ticket("B", "normal")]),
        plan(vec![ticket("A", "large")]),
        plan(vec![]),
    ] {
        let e = d.apply_analyst(&AnalystOp::Plan { plan: bad }).unwrap_err();
        assert_eq!(e.rule(), "draft.plan");
    }
    assert_eq!((d.plan.clone(), d.document.revision), (None, 0));
    d.apply_analyst(&AnalystOp::Plan { plan: one() }).unwrap();
    assert_eq!((d.plan, d.document.revision), (Some(one()), 1));
}

#[test]
fn the_analysts_text_changes_drop_the_plan_and_an_answer_keeps_it() {
    let mut d = planned();
    d.apply_person(&PersonOp::Comment {
        block: "how".into(),
        start: 0,
        end: 6,
        text: "Which test?".into(),
    })
    .unwrap();
    d.apply_analyst(&AnalystOp::Answer {
        comment: 1,
        text: "The store test.".into(),
    })
    .unwrap();
    assert!(d.plan.is_some(), "a comment and its answer keep the plan");
    d.apply_analyst(&AnalystOp::Revise {
        block: "how".into(),
        base: 1,
        content: BlockContent::Text {
            text: "The store test reads it back.".into(),
        },
        depends_on: None,
    })
    .unwrap();
    assert_eq!(d.plan, None, "a revise drops it");
    d.apply_analyst(&AnalystOp::Plan { plan: one() }).unwrap();
    d.apply_analyst(&AnalystOp::Tldr { tldr: Tldr::default() }).unwrap();
    assert_eq!(d.plan, None, "a new TL;DR drops it");
}

#[test]
fn confirming_a_choice_keeps_the_plan_and_another_choice_drops_it() {
    let mut d = planned();
    let pick = |option| PersonOp::Pick {
        block: "store".into(),
        option,
    };
    d.apply_person(&pick(0)).unwrap();
    d.apply_person(&PersonOp::Seen { blocks: vec![] }).unwrap();
    assert!(d.plan.is_some(), "the chosen option confirmed, the Draft seen");
    d.apply_person(&pick(1)).unwrap();
    assert_eq!(d.plan, None);
    let mut d = planned();
    d.apply_person(&PersonOp::Edit {
        block: "how".into(),
        text: "By hand.".into(),
    })
    .unwrap();
    assert_eq!(d.plan, None, "an edit drops it");
}

#[test]
fn accept_keeps_the_plan_and_a_question_that_reopens_drops_it() {
    let mut d = planned();
    d.apply_person(&PersonOp::Pick {
        block: "store".into(),
        option: 0,
    })
    .unwrap();
    d.accept(10).unwrap();
    assert!(d.plan.is_some());
    let ask = decision("meaning", Some(WaitReason::NoRecommendation));
    d.reopen_for_question(false, None, &ask).unwrap();
    assert_eq!(d.plan, None);
}

#[test]
fn an_old_draft_with_no_plan_reads() {
    let mut v = serde_json::to_value(CmDraft::<Value>::new(3).to_wire().unwrap()).unwrap();
    assert!(v.get("plan").is_none(), "no plan is not written");
    v.as_object_mut().unwrap().remove("plan");
    let d: Draft = serde_json::from_value(v).unwrap();
    assert_eq!(d.plan, None);
}
