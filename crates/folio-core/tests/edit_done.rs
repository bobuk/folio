//! The person changes a done document where the host's policy lets them (SPEC §2): five ops, one
//! record for each that changed something, and Done as it was. The model has no clock, so a year
//! is only another `done_at`.
#![cfg(feature = "markdown")]

mod common;

use common::*;
use folio_core::markdown::parse;
use folio_core::result::Choice;
use folio_core::*;
use rstest::rstest;
use serde_json::json;

const LETS: Policy = Policy::standalone().with_done_edits();
const NOW: i64 = 1_800_000_000;
const YEAR: i64 = 365 * 24 * 3600;

/// A done document with one thread, done by `by` at `at`.
fn done_by(by: Author, at: i64) -> Document {
    let policy = Policy::standalone();
    let d = ok(&written(None, &policy), ask("goal", 5, 11, "which ones?"), &policy);
    let kind = Kind::Done { at };
    ok(&d, Op { by, kind }, &policy)
}

fn done() -> Document {
    done_by(Author::Person, NOW)
}

fn own(words: &str) -> Op {
    Op::person(Kind::Own {
        block: "store".into(),
        text: words.into(),
        base: None,
    })
}

fn reply(words: &str) -> Op {
    Op::person(Kind::Reply {
        thread: t(1),
        text: words.into(),
        kind: MessageKind::Question,
    })
}

fn five() -> Vec<Op> {
    vec![
        edit("goal", "Keep all Drafts."),
        pick("store", 1),
        own("In git."),
        ask("p1", 0, 7, "one table?"),
        reply("the old ones too?"),
    ]
}

/// Applies `ops` in order as a host does, with the history it would save.
fn play(doc: &Document, ops: Vec<Op>) -> (Document, DoneHistory) {
    let mut doc = doc.clone();
    let mut history = None;
    for op in ops {
        let c = apply(&doc, op, &LETS).unwrap();
        history = DoneHistory::after(history.as_ref(), &doc, &c);
        doc = c.document;
    }
    (doc, history.unwrap())
}

#[rstest]
fn the_five_ops_change_a_done_document_at_any_time_and_leave_done_as_it_was(
    #[values(Author::Person, Author::Daemon)] by: Author,
    #[values(NOW, NOW - YEAR)] at: i64,
) {
    let was = done_by(by, at);
    let (now, history) = play(&was, five());
    assert_eq!((now.meta.state, now.meta.done_at), (DocState::Done, Some(at)));
    assert_eq!(now.revision, was.revision + 5);
    assert_eq!(now.block("goal").unwrap().text(), "Keep all Drafts.");
    assert_eq!(now.block("store").unwrap().text(), "In git.");
    assert_eq!((now.threads.len(), now.threads[0].messages.len()), (2, 2));
    assert_eq!(history.outcome, was.outcome());
    let ops: Vec<_> = history.edits.iter().map(|e| e.op).collect();
    assert_eq!(
        ops,
        [DoneOp::Edit, DoneOp::Pick, DoneOp::Own, DoneOp::Ask, DoneOp::Reply]
    );
}

#[test]
fn each_change_has_one_exact_record_in_order() {
    let was = done();
    let r = was.revision;
    let (_, history) = play(&was, five());
    let option = |index, label, by| json!({"kind": "option", "index": index, "label": label, "decided_by": by});
    let own = json!({"kind": "own", "decided_by": "person"});
    let want = json!([
        {"revision": r + 1, "by": "person", "op": "edit", "block": "goal",
         "old": "Keep Drafts.", "new": "Keep all Drafts."},
        {"revision": r + 2, "by": "person", "op": "pick", "block": "store",
         "old": "Drafts live in the Board database.", "new": "Drafts live in files.",
         "old_choice": option(0, "a", "agent"), "new_choice": option(1, "b", "person")},
        {"revision": r + 3, "by": "person", "op": "own", "block": "store",
         "old": "Drafts live in files.", "new": "In git.",
         "old_choice": option(1, "b", "person"), "new_choice": own},
        {"revision": r + 4, "by": "person", "op": "ask", "block": "p1",
         "thread": "t0002", "message": "t0002.1", "new": "one table?"},
        {"revision": r + 5, "by": "person", "op": "reply", "block": "goal",
         "thread": "t0001", "message": "t0001.2", "new": "the old ones too?"},
    ]);
    assert_eq!(serde_json::to_value(&history.edits).unwrap(), want);
}

/// A question on words of an option is an Ask too, and gives the option its id: from then on the
/// records of the choice name it.
#[test]
fn a_question_on_a_part_is_recorded_and_the_option_has_its_id_in_the_next_records() {
    let was = done();
    let d = was.block("store").unwrap().content.decision().unwrap().clone();
    let words = PartRange::of_option(&d, PartKind::OptionText, 1, CharRange { start: 0, end: 6 }).unwrap();
    let on_part = Op::person(Kind::AskPart {
        thread: None,
        block: "store".into(),
        words,
        text: "whose?".into(),
        kind: MessageKind::Question,
    });
    let (now, history) = play(&was, vec![on_part, pick("store", 1)]);
    let [asked, picked] = &history.edits[..] else {
        panic!("{:?}", history.edits)
    };
    assert_eq!((asked.op, asked.block.as_str()), (DoneOp::Ask, "store"));
    assert_eq!((asked.old.as_deref(), asked.new.as_str()), (None, "whose?"));
    let id = now.block("store").unwrap().content.decision().unwrap().options[1]
        .id
        .clone();
    assert!(id.is_some());
    assert_eq!(picked.new_choice.as_ref().unwrap().option, id);
    assert_eq!(picked.old_choice.as_ref().unwrap().option, None);
}

#[test]
fn an_edit_of_a_decision_is_an_own_answer_in_its_record() {
    let (_, history) = play(&done(), vec![edit("store", "Nowhere.")]);
    let e = &history.edits[0];
    assert_eq!((e.op, e.new.as_str()), (DoneOp::Edit, "Nowhere."));
    assert_eq!(e.new_choice.as_ref().unwrap().choice, Choice::Own);
}

#[test]
fn without_the_permission_nobody_changes_a_done_document() {
    assert!(!Policy::standalone().person_edits_done && !Policy::cm().person_edits_done);
    let mut old = serde_json::to_value(Policy::cm()).unwrap();
    old.as_object_mut().unwrap().remove("person_edits_done");
    assert_eq!(serde_json::from_value::<Policy>(old).unwrap(), Policy::cm());
    for op in five() {
        let e = apply(&done(), op, &Policy::standalone()).unwrap_err();
        assert_eq!(e.rule(), "done");
    }
}

#[test]
fn the_agent_and_the_daemon_change_nothing_in_a_done_document() {
    let d = done();
    let kinds = five().into_iter().map(|op| op.kind).chain([
        revise(&d, "goal", "Mine.").kind,
        Kind::Answer {
            thread: t(1),
            to: None,
            text: "all".into(),
        },
        Kind::Tldr { tldr: tldr("Mine.") },
        Kind::CloseThread { thread: t(1) },
    ]);
    for kind in kinds {
        for by in [Author::Agent, Author::Daemon] {
            let kind = kind.clone();
            let e = apply(&d, Op { by, kind }, &LETS).unwrap_err();
            assert!(["done", "rights"].contains(&e.rule()), "{by:?}: {e}");
        }
    }
}

#[test]
fn the_permission_is_for_the_five_ops_alone_and_done_is_not_pressed_twice() {
    let d = done();
    let others = [
        Kind::Remove {
            block: "p1".into(),
            base: version(&d, "p1"),
        },
        Kind::CloseThread { thread: t(1) },
        Kind::Reanchor {
            thread: t(1),
            range: None,
            block: None,
            base: None,
        },
        Kind::Add {
            after: None,
            block: text("p2", None, "More.", &[]),
        },
    ];
    for kind in others {
        let e = apply(&d, Op::person(kind), &LETS).unwrap_err();
        assert_eq!(e.rule(), "done");
        assert!(!e.to_string().contains("reopen"), "{e}");
    }
    let e = apply(&d, Op::person(Kind::Done { at: NOW + 1 }), &LETS).unwrap_err();
    assert_eq!(e.rule(), "done.already");
}

#[test]
fn a_stale_or_refused_change_is_refused_as_before_done() {
    let d = done();
    let old = version(&d, "goal");
    let d = ok(&d, edit("goal", "Keep all Drafts."), &LETS);
    let stale = Op::person(Kind::Edit {
        block: "goal".into(),
        base: Some(old),
        text: "Mine.".into(),
    });
    assert!(matches!(apply(&d, stale, &LETS), Err(Error::Stale { .. })));
    for (op, rule) in [
        (pick("store", 9), "pick.option"),
        (pick("goal", 0), "pick.text"),
        (ask("goal", 0, 99, "?"), "ask.range"),
    ] {
        assert_eq!(apply(&d, op, &LETS).unwrap_err().rule(), rule);
    }
    let nowhere = Op::person(Kind::Reply {
        thread: t(7),
        text: "?".into(),
        kind: MessageKind::Question,
    });
    assert!(matches!(apply(&d, nowhere, &LETS), Err(Error::NotFound { .. })));
}

#[test]
fn the_same_words_or_the_same_choice_again_change_and_record_nothing() {
    let (d, history) = play(&done(), vec![pick("store", 1)]);
    let (d, history) = {
        // The same choice again, also after a reload of both.
        let c = apply(&d, pick("store", 1), &LETS).unwrap();
        assert!(c.noop && c.done_edit.is_none() && c.touched.is_empty());
        assert_eq!(DoneHistory::after(Some(&history), &d, &c).as_ref(), Some(&history));
        assert_eq!(c.document, d);
        (d, history)
    };
    let same = d.block("goal").unwrap().text();
    let c = apply(&d, edit("goal", &same), &LETS).unwrap();
    assert!(c.noop && c.done_edit.is_none());
    assert_eq!((c.document, history.edits.len()), (d.clone(), 1));
    let (d, _) = play(&d, vec![own("In git.")]);
    assert!(apply(&d, own("In git."), &LETS).unwrap().noop);
}

/// Before Done nothing is recorded, a reopen ends the history, and the next Done has its own.
#[test]
fn the_history_belongs_to_one_done() {
    let policy = LETS;
    let open = written(None, &policy);
    let c = apply(&open, edit("goal", "Keep all."), &policy).unwrap();
    assert_eq!((&c.done_edit, DoneHistory::after(None, &open, &c)), (&None, None));
    let (d, history) = play(
        &c.document,
        vec![Op::person(Kind::Done { at: NOW }), edit("goal", "Keep some.")],
    );
    assert_eq!(history.outcome.blocks[0].text, "Keep all.");
    let back = apply(&d, Op::person(Kind::Reopen), &policy).unwrap();
    assert_eq!(DoneHistory::after(Some(&history), &d, &back), None);
    let again = apply(&back.document, Op::person(Kind::Done { at: NOW + 1 }), &policy).unwrap();
    let next = DoneHistory::after(None, &back.document, &again).unwrap();
    assert_eq!((next.outcome.done_at, next.edits.len()), (Some(NOW + 1), 0));
}

const OLD: &str = "---
folio: 1
title: Tea
state: done
done_at: 1577934245
---

## Goal {#goal}

Serve tea.

## Cups {#cups .decision by=agent}

Which cups?

- [x] a) Glass {rec}
- [ ] b) Clay
- own:

They are here.
";

/// A file finished long before folio kept such a history: it is changed, printed, and read again
/// with the history the host saved beside it.
#[test]
fn an_old_markdown_file_is_changed_and_stays_done_over_a_reload() {
    let p = parse(OLD);
    assert!(p.folio && !p.has_errors(), "{:?}", p.diagnostics);
    let was = p.doc.clone();
    assert!(was.done());
    let (now, history) = play(&was, vec![edit("goal", "Serve green tea.")]);
    let file = p.print(&now);
    let want = OLD
        .replace("Serve tea.", "Serve green tea.")
        .replace("{#goal}", "{#goal author=person}");
    assert_eq!(file, want);
    let saved = serde_json::to_string(&history).unwrap();

    let read = parse(&file).doc;
    let history: DoneHistory = serde_json::from_str(&saved).unwrap();
    assert_eq!((read.done(), read.meta.done_at), (true, was.meta.done_at));
    let c = apply(&read, pick("cups", 1), &LETS).unwrap();
    let history = DoneHistory::after(Some(&history), &read, &c).unwrap();
    assert_eq!(history.outcome, was.outcome());
    let both: Vec<_> = history
        .edits
        .iter()
        .map(|e| (e.old.as_deref().unwrap(), e.new.as_str()))
        .collect();
    assert_eq!(both, [("Serve tea.", "Serve green tea."), ("Glass", "Clay")]);
}

#[test]
fn a_comment_that_quotes_words_is_after_done_what_it_is_without_them() {
    let quoting = |say: Op| {
        let selected = Selected {
            text: "All the words".into(),
            blocks: vec!["goal".into(), "p1".into()],
            of: None,
        };
        let say = Box::new(say.kind);
        Op::person(Kind::Quoting { selected, say })
    };
    let was = done();
    for say in [ask("p1", 0, 7, "one table?"), reply("the old ones too?")] {
        let plain = apply(&was, say.clone(), &LETS).unwrap();
        let quoted = apply(&was, quoting(say.clone()), &LETS).unwrap();
        assert!(plain.done_edit.is_some());
        assert_eq!(quoted.done_edit, plain.done_edit);
        let e = apply(&was, quoting(say), &Policy::standalone()).unwrap_err();
        assert_eq!(e.rule(), "done");
    }
    // It is no way round the rules for anything else.
    assert!(apply(&was, quoting(edit("goal", "Other words.")), &LETS).is_err());
}
