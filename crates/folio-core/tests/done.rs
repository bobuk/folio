//! Readiness, Done, Reopen and the outcome (CM decisions 157, 166, 424).

mod common;

use common::*;
use folio_core::*;
use rstest::rstest;

fn done(at: i64) -> Op {
    Op::person(Kind::Done { at })
}

#[test]
fn an_empty_document_is_not_ready() {
    let r = Document::default().readiness(&Policy::standalone());
    assert!(r.empty);
    assert!(!r.ready());
}

#[rstest]
#[case::waiting_decision(Some(WaitReason::Scope), false, false)]
#[case::rewrite(None, true, false)]
#[case::open_question(None, false, true)]
fn done_waits_for_decisions_rewrites_and_cm_questions(
    #[case] waits: Option<WaitReason>,
    #[case] rewrite: bool,
    #[case] question: bool,
) {
    let cm = Policy::cm();
    let mut d = written(waits, &cm);
    if rewrite {
        d = ok(&d, pick("store", 1), &cm);
    }
    if question {
        d = ok(&d, ask("goal", 0, 4, "why?"), &cm);
    }
    let err = apply(&d, done(10), &cm).unwrap_err();
    assert_eq!(err.rule(), "not_ready");
    assert_eq!(apply(&d, done(10), &Policy::standalone()).is_ok(), question);
}

#[test]
fn a_done_document_takes_no_more_edits_but_seen_and_reopen() {
    let policy = Policy::cm();
    let d = ok(&written(None, &policy), done(100), &policy);
    assert!(d.done());
    assert_eq!(d.meta.done_at, Some(100));
    for op in [
        Op::person(Kind::Own {
            block: "store".into(),
            text: "x".into(),
            base: None,
        }),
        ask("store", 0, 1, "x"),
    ] {
        let err = apply(&d, op, &policy).unwrap_err();
        assert_eq!((err.rule(), err.exit_code()), ("done", ExitCode::Refused));
    }
    assert_eq!(apply(&d, done(101), &policy).unwrap_err().rule(), "done.already");
    let outcome = d.outcome();
    let seen = ok(&d, Op::person(Kind::Seen { blocks: vec![] }), &policy);
    assert!(seen.done());
    assert_eq!(seen.outcome().blocks, outcome.blocks, "seen does not change the text");
    let back = ok(&d, Op::daemon(Kind::Reopen), &policy);
    assert!(!back.done());
    assert_eq!(back.meta.done_at, None);
    assert_eq!(
        apply(&back, Op::person(Kind::Reopen), &policy).unwrap_err().rule(),
        "open"
    );
}

#[test]
fn the_outcome_lists_choices_suggestions_and_open_threads() {
    let policy = Policy::standalone();
    let d = written(Some(WaitReason::Irreversible), &policy);
    let d = ok(&d, pick("store", 1), &policy);
    let d = ok(&d, revise(&d, "p1", "A file per Draft."), &policy);
    let d = ok(&d, ask("goal", 5, 11, "which drafts?"), &policy);
    let d = ok(&d, done(1_766_000_000), &policy);
    insta::assert_json_snapshot!("outcome", d.outcome());
    insta::assert_json_snapshot!("document", d);
}
