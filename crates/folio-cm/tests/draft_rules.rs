//! CM's draft_tests.rs, run on folio-core through the adapter: the same ops, the same
//! answers, the same JSON as CM's own snapshots.

mod common;

use common::*;
use folio_cm::wire::*;
use folio_cm::{CmDraft, UNDO_SECONDS};

#[test]
fn picking_an_option_puts_its_text_in_and_marks_dependents() {
    let mut d = written(None);
    d.apply_person(&PersonOp::Pick {
        block: "store".into(),
        option: 1,
    })
    .unwrap();
    assert_eq!(d.block_text("store").unwrap(), "Drafts live in files.");
    assert!(d.document.block("p1").unwrap().rewrite);
    assert_eq!(d.readiness().rewriting, vec!["p1"]);
}

#[test]
fn an_analyst_revise_on_a_stale_base_is_refused() {
    let mut d = written(None);
    d.apply_person(&PersonOp::Edit {
        block: "p1".into(),
        text: "Mine.".into(),
    })
    .unwrap();
    let err = d
        .apply_analyst(&AnalystOp::Revise {
            block: "p1".into(),
            base: 1,
            content: BlockContent::Text { text: "Theirs.".into() },
            depends_on: None,
        })
        .unwrap_err();
    assert_eq!(err.rule(), "draft.stale");
    assert_eq!(err.to_string(), "block p1 moved on to version 2; redo on the new text");
    assert_eq!(d.block_text("p1").unwrap(), "Mine.");
}

#[test]
fn a_comment_keeps_its_quote_and_waits_for_an_answer() {
    let mut d = written(None);
    d.apply_person(&PersonOp::Comment {
        block: "goal".into(),
        start: 5,
        end: 11,
        text: "why?".into(),
    })
    .unwrap();
    assert_eq!(d.document.threads[0].anchor.quote, "Drafts");
    assert_eq!(d.readiness().open_comments, vec![1]);
    d.apply_analyst(&AnalystOp::Answer {
        comment: 1,
        text: "Because.".into(),
    })
    .unwrap();
    assert!(d.readiness().ready());
    let err = d
        .apply_person(&PersonOp::Reply {
            comment: 7,
            text: "?".into(),
        })
        .unwrap_err();
    assert_eq!(
        (err.rule(), err.to_string().as_str()),
        ("draft.no_comment", "comment 7 does not exist")
    );
}

/// CM keeps no text around a quote, so nothing tells which of the same words the comment is on.
#[test]
fn a_stored_comment_on_repeated_words_does_not_go_to_the_end_of_the_block() {
    let mut d = written(None);
    d.apply_person(&PersonOp::Edit {
        block: "goal".into(),
        text: "Keep Drafts, show Drafts".into(),
    })
    .unwrap();
    d.apply_person(&PersonOp::Comment {
        block: "goal".into(),
        start: 5,
        end: 11,
        text: "why?".into(),
    })
    .unwrap();
    let d = CmDraft::from_wire(d.to_wire().unwrap()).unwrap();
    let found = d.document.find(&d.document.threads[0].anchor);
    assert_eq!(found, folio_core::Found::Ambiguous { count: 2 });
}

#[test]
fn auto_accept_only_when_nobody_had_to_wait() {
    let mut d = written(None);
    assert!(d.try_auto_accept(100));
    assert_eq!(
        wire_json(&d)["state"],
        serde_json::json!({"state": "accepted", "at": 100, "auto": true, "undo_until": 100 + UNDO_SECONDS})
    );
    let mut w = written(Some(WaitReason::Scope));
    assert!(!w.try_auto_accept(100));
    w.apply_person(&PersonOp::Pick {
        block: "store".into(),
        option: 0,
    })
    .unwrap();
    assert!(!w.try_auto_accept(100), "the person decided: they press Accept");
    w.accept(100).unwrap();
}

#[test]
fn undo_inside_the_window_and_back_only_before_a_work_run() {
    let mut d = written(None);
    d.try_auto_accept(100);
    assert_eq!(d.reopen(200, true, false).unwrap(), Reopen::Undo);
    d.try_auto_accept(1_000);
    let late = 1_000 + UNDO_SECONDS + 1;
    assert_eq!(d.clone().reopen(late, false, false).unwrap(), Reopen::Back);
    assert_eq!(
        d.reopen(late, true, false).unwrap_err().rule(),
        "draft.reopen.run_started"
    );
}

#[test]
fn no_undo_and_no_back_once_tickets_are_made() {
    let mut d = written(None);
    d.try_auto_accept(100);
    for at in [200, 100 + UNDO_SECONDS + 1] {
        let err = d.clone().reopen(at, false, true).unwrap_err();
        assert_eq!(err.rule(), "draft.reopen.tickets");
    }
    assert!(d.accepted());
}

#[test]
fn a_repair_accepts_an_open_draft_once_and_clears_rewrites() {
    let mut d = written(None);
    d.try_auto_accept(100);
    d.reopen(200, false, false).unwrap();
    d.document.blocks[0].rewrite = true;
    assert!(d.repair_accepted(100));
    assert_eq!(
        wire_json(&d)["state"],
        serde_json::json!({"state": "accepted", "at": 100, "auto": false, "undo_until": null})
    );
    assert!(d.readiness().rewriting.is_empty());
    assert!(!d.repair_accepted(100));
}

#[test]
fn ambig_question_reopens_an_accepted_draft_before_tickets_only() {
    let mut d = written(None);
    d.try_auto_accept(100);
    let mut ask = decision("meaning", Some(WaitReason::NoRecommendation));
    let other = decision("other", Some(WaitReason::Scope));
    let refused = |d: &CmDraft, tickets: bool, b: &NewBlock| {
        d.clone()
            .reopen_for_question(tickets, None, b)
            .unwrap_err()
            .rule()
            .to_string()
    };
    assert_eq!(refused(&d, true, &ask), "draft.reopen.tickets");
    assert_eq!(refused(&d, false, &other), "draft.accepted");
    let plain = text("t", Section::WhatWeDo, "x", &[]);
    assert_eq!(refused(&d, false, &plain), "draft.accepted");
    let version = d.document.revision;
    d.reopen_for_question(false, Some("store"), &ask).unwrap();
    assert!(!d.accepted());
    assert_eq!(d.document.revision, version + 1);
    assert_eq!(d.document.blocks[2].id, "meaning");
    assert_eq!(d.readiness().waiting, ["meaning"]);
    assert_eq!(
        d.reopen_for_question(false, None, &ask).unwrap_err().rule(),
        "draft.open"
    );
    // A decision the person already made does not wait: it reopens nothing.
    if let BlockContent::Decision(x) = &mut ask.content {
        x.decided_by = DraftAuthor::Person;
    }
    let mut again = written(None);
    again.try_auto_accept(1);
    assert_eq!(refused(&again, false, &ask), "draft.accepted");
}

#[test]
fn an_accepted_draft_takes_no_more_edits() {
    let mut d = written(None);
    d.try_auto_accept(1);
    for op in [
        PersonOp::Own {
            block: "store".into(),
            text: "x".into(),
        },
        PersonOp::Comment {
            block: "store".into(),
            start: 0,
            end: 1,
            text: "x".into(),
        },
    ] {
        let err = d.apply_person(&op).unwrap_err();
        assert_eq!(err.rule(), "draft.accepted");
        assert_eq!(
            err.to_string(),
            "the Draft is accepted; turn it back into a Draft first"
        );
    }
    assert_eq!(d.apply_analyst(&write_op()).unwrap_err().rule(), "draft.accepted");
    assert_eq!(d.accept(2).unwrap_err().to_string(), "the Draft is already accepted");
}

#[test]
fn seen_works_in_an_accepted_draft() {
    let mut d = written(None);
    d.try_auto_accept(1);
    let spec = d.spec();
    d.apply_person(&PersonOp::Seen { blocks: vec![] }).unwrap();
    assert!(d.accepted());
    assert!(d.document.blocks.iter().all(|b| b.seen));
    let after = d.spec();
    assert_eq!(after.markdown, spec.markdown);
    assert_eq!(after.tldr, spec.tldr);
    assert_eq!(after.decisions, spec.decisions);
}

#[test]
fn the_draft_and_its_spec_read_as_cms_snapshots() {
    let mut d = written(Some(WaitReason::Irreversible));
    d.apply_person(&PersonOp::Own {
        block: "store".into(),
        text: "Drafts live in SQLite, ops in a log.".into(),
    })
    .unwrap();
    d.apply_person(&PersonOp::Add {
        id: "b1".into(),
        section: Section::Bounds,
        after: None,
        text: "No web.".into(),
    })
    .unwrap();
    let want: serde_json::Value = serde_json::from_str(&fixture("draft_tests__draft.json")).unwrap();
    assert_eq!(
        serde_json::to_string_pretty(&wire_json(&d)).unwrap(),
        serde_json::to_string_pretty(&want).unwrap()
    );
    let spec: serde_json::Value = serde_json::from_str(&fixture("draft_tests__spec.json")).unwrap();
    assert_eq!(serde_json::to_value(d.spec()).unwrap(), spec);
}

#[test]
fn not_ready_names_what_holds_the_draft() {
    let mut d = written(Some(WaitReason::Scope));
    let err = d.accept(1).unwrap_err();
    assert_eq!(err.rule(), "draft.not_ready");
    assert_eq!(
        err.to_string(),
        "waiting [\"store\"], rewriting [], open comments [], empty false"
    );
    let err = CmDraft::<serde_json::Value>::new(1).accept(1).unwrap_err();
    assert!(err.to_string().ends_with("empty true"));
}

#[test]
fn a_first_write_keeps_the_persons_blocks() {
    let mut d: CmDraft = CmDraft::new(1);
    let mine = PersonOp::Add {
        id: "mine".into(),
        section: Section::Bounds,
        after: None,
        text: "No web.".into(),
    };
    d.apply_person(&mine).unwrap();
    let write = AnalystOp::Write {
        tldr: tldr("Drafts in SQLite."),
        blocks: vec![
            text("goal", Section::Goal, "Keep Drafts.", &[]),
            text("bound", Section::Bounds, "No sync.", &[]),
        ],
    };
    d.apply_analyst(&write).unwrap();
    let ids: Vec<&str> = d.document.blocks.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["goal", "mine", "bound"]);
    let mut clash: CmDraft = CmDraft::new(1);
    clash.apply_person(&mine).unwrap();
    let was = clash.clone();
    let err = clash
        .apply_analyst(&AnalystOp::Write {
            tldr: tldr("x"),
            blocks: vec![text("mine", Section::Bounds, "Mine too.", &[])],
        })
        .unwrap_err();
    assert_eq!(
        (err.rule(), err.to_string().as_str()),
        ("draft.block_id", "block mine exists")
    );
    assert_eq!(clash, was);
}

#[test]
fn a_write_after_the_analyst_started_is_refused_when_the_person_touched() {
    let mut d = written(None);
    d.apply_person(&PersonOp::Add {
        id: "mine".into(),
        section: Section::Bounds,
        after: None,
        text: "No web.".into(),
    })
    .unwrap();
    let again = AnalystOp::Write {
        tldr: tldr("x"),
        blocks: vec![text("goal", Section::Goal, "x", &[])],
    };
    assert_eq!(d.apply_analyst(&again).unwrap_err().rule(), "draft.write.touched");
    let mut d = written(None);
    d.apply_analyst(&AnalystOp::Write {
        tldr: tldr("x"),
        blocks: vec![text("g2", Section::Goal, "x", &[])],
    })
    .unwrap();
    let ids: Vec<&str> = d.document.blocks.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["g2"]);
    assert_eq!(wire_json(&d)["blocks"][0]["version"], 1);
}
