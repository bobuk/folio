//! The person changes an accepted Draft where CM's host lets them (SPEC §6): the state stays
//! accepted, the Draft carries its history through both of its JSON forms and through a replay,
//! and the old deadline of an auto-accept is data that no rule reads.

mod common;

use common::*;
use folio_cm::replay::{replay, replay_by};
use folio_cm::wire::*;
use folio_cm::{CmDraft, DONE_EDITS_POLICY, POLICY};
use folio_core::{DoneOp, Policy};
use rstest::rstest;
use serde_json::{Value, json};

const LETS: &Policy = &DONE_EDITS_POLICY;
const NOW: i64 = 1_800_000_000;
const YEAR: i64 = 365 * 24 * 3600;

fn comment() -> PersonOp {
    PersonOp::Comment {
        block: "goal".into(),
        start: 5,
        end: 11,
        text: "Which ones?".into(),
    }
}

fn edit(block: &str, text: &str) -> PersonOp {
    let (block, text) = (block.into(), text.into());
    PersonOp::Edit { block, text }
}

fn pick(option: usize) -> PersonOp {
    let block = "store".into();
    PersonOp::Pick { block, option }
}

fn five() -> Vec<PersonOp> {
    vec![
        edit("p1", "A file per Draft."),
        pick(1),
        PersonOp::Own {
            block: "store".into(),
            text: "In git.".into(),
        },
        comment(),
        PersonOp::Reply {
            comment: 1,
            text: "All of them?".into(),
        },
    ]
}

/// A Draft accepted by the person or by itself.
fn accepted(auto: bool, at: i64) -> CmDraft {
    let mut d = written(None);
    if auto {
        assert!(d.try_auto_accept(at));
    } else {
        d.accept(at).unwrap();
    }
    d
}

fn change(d: &mut CmDraft, op: &PersonOp) {
    let c = d.apply_person_on(op, None, LETS).unwrap();
    assert!(c.done_edit.is_some(), "{op:?}");
}

/// The Draft after CM stored its wire form and read it again.
fn over_wire(d: &CmDraft) -> CmDraft {
    let json = serde_json::to_string(&d.to_wire().unwrap()).unwrap();
    CmDraft::from_wire(serde_json::from_str(&json).unwrap()).unwrap()
}

/// The Draft after a reload of its own form.
fn over_store(d: &CmDraft) -> CmDraft {
    serde_json::from_str(&serde_json::to_string(d).unwrap()).unwrap()
}

#[rstest]
fn the_five_ops_change_an_accepted_draft_and_keep_how_it_was_accepted(
    #[values(true, false)] auto: bool,
    #[values(NOW, NOW - YEAR)] at: i64,
) {
    let was = accepted(auto, at);
    let mut d = was.clone();
    for op in five() {
        change(&mut d, &op);
        // Each change is on a Draft that CM has just loaded.
        let wired = over_wire(&d);
        assert_eq!(wire_json(&wired).to_string(), wire_json(&d).to_string());
        assert_eq!(wired.done_history, d.done_history);
        d = over_store(&d);
    }
    assert_eq!(
        wire_json(&d)["state"],
        json!({"state": "accepted", "at": at, "auto": auto, "undo_until": null})
    );
    assert_eq!(d.lifecycle, was.lifecycle);
    let history = d.done_history.as_ref().unwrap();
    assert_eq!(history.outcome, was.document.outcome());
    let got: Vec<_> = history
        .edits
        .iter()
        .map(|e| (e.revision, e.op, e.old.as_deref(), e.new.as_str()))
        .collect();
    let want = [
        (2, DoneOp::Edit, Some("A table per Draft."), "A file per Draft."),
        (
            3,
            DoneOp::Pick,
            Some("Drafts live in the Board database."),
            "Drafts live in files.",
        ),
        (4, DoneOp::Own, Some("Drafts live in files."), "In git."),
        (5, DoneOp::Ask, None, "Which ones?"),
        (6, DoneOp::Reply, None, "All of them?"),
    ]
    .map(|(n, op, old, new)| (n + was.document.revision - 1, op, old, new));
    assert_eq!(got, want);
    assert_eq!((d.block_version("p1"), d.block_version("store")), (2, 3));
}

#[test]
fn an_accepted_draft_takes_none_of_the_five_without_the_permission() {
    let was = accepted(true, NOW);
    for op in five() {
        let mut d = was.clone();
        assert_eq!(d.apply_person(&op).unwrap_err().rule(), "draft.accepted");
        let e = d.apply_person_on(&op, None, &POLICY).unwrap_err();
        assert_eq!(e.rule(), "draft.accepted");
        assert_eq!(d, was);
    }
    let wire = wire_json(&was);
    assert!(wire.get("done_history").is_none(), "CM's JSON is as it was");
}

#[test]
fn the_analyst_and_other_ops_of_the_person_are_refused_in_an_accepted_draft() {
    let mut d = accepted(true, NOW);
    change(&mut d, &comment());
    let was = d.clone();
    let answer = AnalystOp::Answer {
        comment: 1,
        text: "All.".into(),
    };
    for op in [answer, write_op(), AnalystOp::Tldr { tldr: tldr("x") }] {
        assert_eq!(d.apply_analyst(&op).unwrap_err().rule(), "draft.accepted");
    }
    let add = PersonOp::Add {
        id: "mine".into(),
        section: Section::Bounds,
        after: None,
        text: "No web.".into(),
    };
    let e = d.apply_person_on(&add, None, LETS).unwrap_err();
    assert_eq!(e.rule(), "draft.accepted");
    assert_eq!(d, was);
}

#[test]
fn a_stale_a_refused_and_a_repeated_change_leave_the_draft_and_its_history() {
    let mut d = accepted(false, NOW);
    let base = d.document.block("p1").unwrap().content_version();
    let c = d.apply_person_on(&edit("p1", "A file."), Some(base), LETS).unwrap();
    assert!(c.done_edit.is_some(), "an edit on the version the person saw");
    let was = d.clone();
    let e = d.apply_person_on(&edit("p1", "Mine."), Some(base), LETS).unwrap_err();
    assert_eq!(e.rule(), "draft.stale");
    for op in [pick(9), edit("gone", "x")] {
        d.apply_person_on(&op, None, LETS).unwrap_err();
    }
    let c = d.apply_person_on(&edit("p1", "A file."), None, LETS).unwrap();
    assert!(c.noop && c.done_edit.is_none());
    assert_eq!(d, was);
}

/// Only `seen` comes between Accept and the first change: the outcome is still the one of Accept.
#[test]
fn what_the_person_looked_at_first_is_not_in_the_outcome_of_accept() {
    let mut d = accepted(true, NOW);
    let outcome = d.document.outcome();
    d.apply_person_on(&PersonOp::Seen { blocks: vec![] }, None, LETS)
        .unwrap();
    change(&mut d, &edit("goal", "Keep all."));
    let history = d.done_history.unwrap();
    assert_eq!((history.outcome, history.edits.len()), (outcome, 1));
}

/// A Draft CM accepted by itself with the old deadline, `then` long before now.
fn legacy(then: i64) -> Value {
    let mut v = wire_json(&accepted(true, then));
    v["state"]["undo_until"] = json!(then + 600);
    v
}

#[rstest]
#[case::the_deadline_is_ahead(NOW)]
#[case::it_is_long_over(NOW - YEAR)]
fn an_old_deadline_goes_through_unread_and_unchanged(#[case] at: i64) {
    let old = legacy(at);
    let mut d = CmDraft::<Value>::from_wire(serde_json::from_value(old.clone()).unwrap()).unwrap();
    assert_eq!(wire_json(&d).to_string(), old.to_string());
    assert_eq!(over_store(&d), d);
    // It opens nothing by itself, and a change leaves it where it was.
    assert_eq!(d.apply_person(&pick(1)).unwrap_err().rule(), "draft.accepted");
    change(&mut d, &pick(1));
    assert_eq!(wire_json(&over_wire(&d))["state"], old["state"]);
}

/// The log CM keeps: accepted, changed a year later.
fn log() -> Vec<(DraftOp, i64)> {
    let write = AnalystOp::Write {
        tldr: tldr("Drafts in SQLite."),
        blocks: vec![
            text("goal", Section::Goal, "Keep Drafts.", &[]),
            decision("store", None),
            text("p1", Section::WhatWeDo, "A table per Draft.", &["store"]),
        ],
    };
    let accept = DraftOp::Daemon {
        step: "auto_accept".into(),
    };
    let later = five()
        .into_iter()
        .zip(NOW + YEAR..)
        .map(|(op, at)| (DraftOp::Person(op), at));
    [(DraftOp::Analyst(write), NOW - 1), (accept, NOW)]
        .into_iter()
        .chain(later)
        .collect()
}

#[test]
fn a_log_with_changes_after_accept_replays_to_the_same_draft_and_history() {
    let mut want = accepted(true, NOW);
    five().iter().for_each(|op| change(&mut want, op));
    let stored = serde_json::to_string(&log()).unwrap();
    let read = || serde_json::from_str::<Vec<(DraftOp, i64)>>(&stored).unwrap();
    assert_eq!(replay_by(1, read(), LETS).unwrap(), want);
    assert!(replay(1, read()).is_err(), "not without the permission");
}

/// The question of decision 531 still opens an accepted Draft; the next Accept has its own outcome.
#[test]
fn a_question_that_reopens_a_changed_draft_ends_the_history_of_that_accept() {
    let mut d = accepted(true, NOW);
    change(&mut d, &edit("goal", "Keep all."));
    let ask = decision("meaning", Some(WaitReason::NoRecommendation));
    d.reopen_for_question(false, None, &ask).unwrap();
    assert_eq!((d.accepted(), &d.done_history), (false, &None));
}
