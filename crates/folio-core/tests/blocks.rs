//! Rules of blocks, ported from CM's draft_tests.rs (decisions 45, 165).

mod common;

use common::*;
use folio_core::*;
use rstest::rstest;

#[rstest]
#[case(Policy::standalone())]
#[case(Policy::cm())]
fn the_persons_op_always_applies(#[case] policy: Policy) {
    let d = written(None, &policy);
    let d = ok(&d, revise(&d, "p1", "Theirs."), &policy);
    let d = ok(&d, edit("p1", "Mine."), &policy);
    assert_eq!(d.block("p1").unwrap().text(), "Mine.");
}

#[rstest]
#[case(Policy::standalone())]
#[case(Policy::cm())]
fn an_agent_revise_on_a_stale_base_is_refused(#[case] policy: Policy) {
    let d = written(None, &policy);
    let late = revise(&d, "p1", "Theirs.");
    let d = ok(&d, edit("p1", "Mine."), &policy);
    let err = apply(&d, late, &policy).unwrap_err();
    assert_eq!(err.rule(), "stale");
    assert_eq!(err.exit_code(), ExitCode::PreconditionFailed);
    assert!(matches!(&err, Error::Stale { current, .. } if *current == version(&d, "p1").to_string()));
    assert_eq!(d.block("p1").unwrap().text(), "Mine.");
}

#[test]
fn a_first_write_keeps_the_persons_blocks() {
    let policy = Policy::cm();
    let add = Op::person(Kind::Add {
        after: None,
        block: text("mine", Some(Section::Bounds), "No web.", &[]),
    });
    let d = ok(&Document::default(), add, &policy);
    assert!(!d.agent_started());
    let before = d.block("mine").unwrap().clone();
    let write = Op::agent(Kind::Write {
        tldr: tldr("Drafts in SQLite."),
        blocks: vec![
            text("goal", Some(Section::Goal), "Keep Drafts.", &[]),
            text("bound", Some(Section::Bounds), "No sync.", &[]),
        ],
    });
    let d = ok(&d, write, &policy);
    assert!(d.agent_started());
    assert_eq!(d.block("mine"), Some(&before));
    assert_eq!(ids(&d), ["goal", "mine", "bound"]);
    assert_eq!(d.block("goal").unwrap().author, Author::Agent);
}

#[test]
fn a_write_with_a_persons_block_id_is_refused_whole() {
    let policy = Policy::cm();
    let add = Op::person(Kind::Add {
        after: None,
        block: text("mine", Some(Section::Bounds), "No web.", &[]),
    });
    let d = ok(&Document::default(), add, &policy);
    let write = Op::agent(Kind::Write {
        tldr: tldr("x"),
        blocks: vec![
            text("goal", Some(Section::Goal), "Keep Drafts.", &[]),
            text("mine", Some(Section::Bounds), "Mine too.", &[]),
        ],
    });
    assert_eq!(apply(&d, write, &policy).unwrap_err().rule(), "block_id");
}

#[test]
fn a_write_after_the_agent_started_is_refused_once_the_person_touched() {
    let policy = Policy::cm();
    let d = written(None, &policy);
    let again = || {
        Op::agent(Kind::Write {
            tldr: tldr("x"),
            blocks: vec![text("g2", Some(Section::Goal), "x", &[])],
        })
    };
    let touched = ok(&d, edit("goal", "Mine."), &policy);
    assert_eq!(apply(&touched, again(), &policy).unwrap_err().rule(), "write.touched");
    let c = apply(&d, again(), &policy).unwrap();
    assert_eq!(ids(&c.document), ["g2"]);
    assert_eq!(c.removed, ["goal", "store", "p1"]);
}

#[test]
fn an_agent_change_is_unseen_and_a_persons_is_seen() {
    let policy = Policy::cm();
    let d = written(None, &policy);
    assert!(d.blocks.iter().all(|b| !b.seen));
    let d = ok(&d, edit("goal", "Mine."), &policy);
    assert!(d.block("goal").unwrap().seen);
    let d = ok(&d, revise(&d, "goal", "Theirs."), &policy);
    assert!(!d.block("goal").unwrap().seen);
    let one = ok(
        &d,
        Op::person(Kind::Seen {
            blocks: vec!["p1".into()],
        }),
        &policy,
    );
    assert_eq!(one.blocks.iter().filter(|b| b.seen).count(), 1);
    let all = ok(&d, Op::person(Kind::Seen { blocks: vec![] }), &policy);
    assert!(all.blocks.iter().all(|b| b.seen));
}

#[test]
fn a_revise_or_an_edit_clears_the_rewrite_mark() {
    let policy = Policy::cm();
    let d = ok(&written(None, &policy), pick("store", 1), &policy);
    assert!(d.block("p1").unwrap().rewrite);
    assert!(!ok(&d, revise(&d, "p1", "Files."), &policy).block("p1").unwrap().rewrite);
    assert!(!ok(&d, edit("p1", "Files."), &policy).block("p1").unwrap().rewrite);
}

#[rstest]
#[case(1, Some(0), "decision.options")]
#[case(7, Some(0), "decision.options")]
#[case(2, Some(2), "decision.index")]
fn a_decision_has_two_to_six_options_and_indexes_in_range(
    #[case] n: usize,
    #[case] chosen: Option<usize>,
    #[case] rule: &str,
) {
    let mut d = decision_content(None);
    d.options = (0..n)
        .map(|i| DecisionOption {
            id: None,
            label: i.to_string(),
            text: format!("Option {i}."),
        })
        .collect();
    d.chosen = chosen;
    let mut block = decision("q", None);
    block.content = Content::Decision(d);
    let op = Op::agent(Kind::Add { after: None, block });
    let doc = written(None, &Policy::cm());
    assert_eq!(apply(&doc, op, &Policy::cm()).unwrap_err().rule(), rule);
}

#[test]
fn option_labels_are_unique_in_a_file_but_cm_never_checked() {
    let mut block = decision("q", None);
    if let Content::Decision(d) = &mut block.content {
        d.options[1].label = d.options[0].label.clone();
    }
    let op = Op::agent(Kind::Add { after: None, block });
    let doc = written(None, &Policy::cm());
    assert!(apply(&doc, op.clone(), &Policy::cm()).is_ok());
    assert_eq!(
        apply(&doc, op, &Policy::standalone()).unwrap_err().rule(),
        "decision.labels"
    );
}

#[test]
fn an_add_goes_after_its_block_or_to_the_end_of_its_section() {
    let policy = Policy::cm();
    let d = written(None, &policy);
    let add = |after: Option<&str>, section| {
        Op::person(Kind::Add {
            after: after.map(str::to_string),
            block: text("new", Some(section), "x", &[]),
        })
    };
    assert_eq!(
        ids(&ok(&d, add(None, Section::Goal), &policy)),
        ["goal", "new", "store", "p1"]
    );
    assert_eq!(
        ids(&ok(&d, add(Some("store"), Section::Bounds), &policy)),
        ["goal", "store", "new", "p1"]
    );
    assert_eq!(
        apply(&d, add(Some("nope"), Section::Goal), &policy).unwrap_err().rule(),
        "no_block"
    );
}

#[rstest]
#[case(Op::person(Kind::Write { tldr: tldr("x"), blocks: vec![] }))]
#[case(Op::person(Kind::Tldr { tldr: tldr("x") }))]
#[case(Op::agent(Kind::Edit { block: "p1".into(), base: None, text: "x".into() }))]
#[case(Op::agent(Kind::Own { block: "store".into(), base: None, text: "x".into() }))]
#[case(Op::agent(Kind::Seen { blocks: vec![] }))]
#[case(Op::agent(Kind::Done { at: 1 }))]
#[case(Op::agent(Kind::Reopen))]
#[case(Op::daemon(Kind::Edit { block: "p1".into(), base: None, text: "x".into() }))]
fn each_author_may_do_only_its_own_ops(#[case] op: Op) {
    let policy = Policy::cm();
    let err = apply(&written(None, &policy), op, &policy).unwrap_err();
    assert_eq!((err.rule(), err.exit_code()), ("rights", ExitCode::Refused));
}

#[test]
fn every_applied_op_grows_the_revision_by_one() {
    let policy = Policy::cm();
    let d = written(None, &policy);
    assert_eq!(d.revision, 1);
    let d = ok(&d, Op::person(Kind::Seen { blocks: vec![] }), &policy);
    let d = ok(&d, pick("store", 0), &policy);
    assert_eq!(d.revision, 3);
    assert!(apply(&d, edit("nope", "x"), &policy).is_err());
}

fn remove(doc: &Document, block: &str) -> Kind {
    Kind::Remove {
        block: block.into(),
        base: version(doc, block),
    }
}

#[test]
fn a_block_is_removed_only_at_the_version_that_was_read() {
    let policy = Policy::standalone();
    let d = written(None, &policy);
    let late = remove(&d, "p1");
    let moved = ok(&d, edit("p1", "Mine."), &policy);
    assert_eq!(
        apply(&moved, Op::agent(late.clone()), &policy).unwrap_err().rule(),
        "stale"
    );
    let c = apply(&d, Op::agent(late), &policy).unwrap();
    assert_eq!(ids(&c.document), ["goal", "store"]);
    assert_eq!((c.removed, c.text_changed), (vec!["p1".to_string()], true));
}

#[test]
fn a_block_with_a_thread_or_a_dependent_is_not_removed() {
    let policy = Policy::standalone();
    let d = written(None, &policy);
    let refused = |d: &Document, id: &str| apply(d, Op::agent(remove(d, id)), &policy).unwrap_err();
    assert_eq!(refused(&d, "store").rule(), "remove.depends_on");
    let asked = ok(&d, ask("p1", 0, 7, "why?"), &policy);
    assert_eq!(refused(&asked, "p1").rule(), "remove.thread");
    let closed = ok(&asked, Op::person(Kind::CloseThread { thread: t(1) }), &policy);
    assert_eq!(
        refused(&closed, "p1").rule(),
        "remove.thread",
        "a closed one is kept too"
    );
}

#[test]
fn only_the_person_removes_what_they_decided() {
    let policy = Policy::standalone();
    let d = written(None, &policy);
    let d = ok(&d, Op::agent(remove(&d, "p1")), &policy);
    let d = ok(&d, pick("store", 1), &policy);
    let err = apply(&d, Op::agent(remove(&d, "store")), &policy).unwrap_err();
    assert_eq!(err.rule(), "decision.person_decided");
    assert_eq!(ids(&ok(&d, Op::person(remove(&d, "store")), &policy)), ["goal"]);
}
