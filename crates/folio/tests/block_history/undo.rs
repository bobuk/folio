//! Taking back an action of the person: only what it changed, and never over a later change.

use folio::host::{EventKind, revert};
use folio_core::{ActionKind, Author, Cause, Kind, Op, Policy, Revert, Stopped, SuggestionStatus, Writer};
use rstest::rstest;

use crate::common::notes::*;

const GOAL: &str = "Keep every note in one place.";
const STEPS: &str = "Write the reader.\n\nThen the writer.\n\nThen the tests.";

/// The rule an undo was stopped by, when a later change lies over it.
fn over(out: Result<folio::host::Applied, Stopped>) -> &'static str {
    match out {
        Err(Stopped::Over(o)) => o.why.rule(),
        other => panic!("not stopped: {other:?}"),
    }
}

#[test]
fn undoing_every_action_one_by_one_gives_the_document_back() {
    let n = notes();
    let t = n.ask("goal", Some("one place"), 1);
    let whole = n.ask("risks", None, 2);
    n.answer(&whole, "Since disks are small.", 3);
    let quoted = n.suggest(&t, "one folder", 4);
    let all = n.suggest(&whole, "A lost disk.", 5);
    let mut texts = vec![n.text()];
    let mut done = Vec::new();
    let mut act = |a: folio::host::Applied| {
        texts.push(n.text());
        done.push(a.action.expect("the action can be undone"));
    };
    act(n.pick("store", 1, 10));
    act(n.own("store", "On paper", 11));
    act(n.pick("sync", 0, 12));
    act(n.edit("steps", "One.", 13));
    act(n.restore("steps", STEPS, 14));
    act(n.accept(&quoted, 15));
    act(n.accept(&all, 16));
    act(n.person(Kind::CloseThread { thread: whole.clone() }, 17));
    texts.pop();
    for (a, before) in done.into_iter().rev().zip(texts.into_iter().rev()) {
        let kind = a.kind;
        let out = n.undo(a, 30).unwrap();
        assert!(out.action.is_none(), "an undo is no action to undo");
        assert_eq!(n.text(), before, "after the undo of {kind:?}");
    }
    let doc = n.doc();
    assert_eq!(doc.thread(&whole).unwrap().messages.len(), 2);
    assert!(!n.confirmed("store") && !n.confirmed("sync"));
    assert!(n.marked().is_empty());
}

#[test]
fn an_undo_is_a_new_change_with_a_version_of_its_own() {
    let n = notes();
    let a = n.edit("goal", "One.", 10).action.unwrap();
    let event = a.id;
    n.undo(a, 20).unwrap();
    let cause = Cause::Undone {
        action: folio_core::ActionKind::Edit,
        event,
    };
    assert_eq!(n.told("goal")[2], (Writer::Person, cause, GOAL.into()));
}

#[test]
fn a_choice_goes_back_to_the_one_before_with_its_confirmation() {
    let n = notes();
    n.pick("store", 0, 10);
    let a = n.pick("store", 1, 11).action.unwrap();
    n.undo(a, 12).unwrap();
    assert_eq!(n.body("store"), "Where do notes live? [a]");
    assert!(n.confirmed("store"), "the person had confirmed it");
    let open = Notes::new(&NOTES.replace("- [x] a) SQLite", "- [ ] a) SQLite"));
    let a = open.pick("store", 1, 10).action.unwrap();
    open.undo(a, 11).unwrap();
    assert_eq!(open.body("store"), "Where do notes live? []", "there was no choice");
}

#[rstest]
#[case::the_question("Where do notes live?", "Which store?")]
#[case::an_option("one per note", "one per day")]
fn an_earlier_choice_does_not_come_back_under_other_words(#[case] from: &str, #[case] to: &str) {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    n.by_hand(from, to);
    let before = n.text();
    assert_eq!(over(n.undo(a, 11)), "undo.wording");
    assert_eq!(n.text(), before);
}

#[test]
fn a_later_change_of_the_same_words_stops_an_undo_with_both_versions() {
    let n = notes();
    let a = n.edit("goal", "Mine.", 10).action.unwrap();
    n.revise("goal", "The agent's.", 11);
    let before = (n.text(), n.sidecars());
    let Err(Stopped::Over(o)) = n.undo(a, 12) else {
        panic!("the agent's words went");
    };
    assert_eq!(o.why.rule(), "undo.over");
    let said = [o.left.as_ref(), o.now.as_ref()].map(|p| words(p.unwrap()));
    assert_eq!(said, ["Mine.", "The agent's."]);
    assert_eq!((n.text(), n.sidecars()), before);

    let picked = n.pick("store", 1, 20).action.unwrap();
    n.own("store", "On paper", 21);
    assert_eq!(over(n.undo(picked, 22)), "undo.over", "another window chose again");
    let t = n.ask("risks", None, 30);
    let closed = n.person(Kind::CloseThread { thread: t.clone() }, 31).action.unwrap();
    n.person(Kind::ReopenThread { thread: t }, 32);
    assert_eq!(over(n.undo(closed, 33)), "undo.over");
}

#[test]
fn words_of_another_paragraph_stay_when_an_edit_goes() {
    let n = notes();
    let mine = STEPS.replace("the reader", "a reader");
    let a = n.edit("steps", &mine, 10).action.unwrap();
    n.by_hand("Then the tests.", "Then the tests, by hand.");
    n.undo(a, 11).unwrap();
    assert_eq!(n.body("steps"), STEPS.replace("the tests.", "the tests, by hand."));
}

#[test]
fn a_heading_changed_meanwhile_stays_when_only_the_words_are_undone() {
    let n = notes();
    let a = n.edit("goal", "Mine.", 10).action.unwrap();
    n.by_hand("## Goal", "## Aim");
    n.undo(a, 11).unwrap();
    let doc = n.doc();
    let b = doc.block("goal").unwrap();
    assert_eq!((b.heading.as_deref(), b.text().as_str()), (Some("Aim"), GOAL));
}

#[rstest]
#[case::quoted(Some("one place"), "one folder", "Keep every note in one folder.")]
#[case::whole(None, "Shorter.", "Shorter.")]
fn an_accepted_suggestion_waits_again_at_its_words(
    #[case] quote: Option<&str>,
    #[case] text: &str,
    #[case] accepted: &str,
) {
    let n = notes();
    let t = n.ask("goal", quote, 1);
    let s = n.suggest(&t, text, 2);
    let anchor = n.doc().thread(&t).unwrap().anchor.clone();
    let a = n.accept(&s, 10).action.unwrap();
    assert_eq!(n.body("goal"), accepted);
    let p = n.preview(&Revert::Undo(Box::new(a.clone()))).unwrap();
    assert_eq!(p.suggestions, [(s.clone(), SuggestionStatus::Proposed)]);
    n.undo(a, 11).unwrap();
    let doc = n.doc();
    let back = doc.suggestion(&s).unwrap().1;
    assert_eq!((back.status, back.text.as_str()), (SuggestionStatus::Proposed, text));
    assert_eq!(doc.thread(&t).unwrap().anchor, anchor);
    assert_eq!(n.body("goal"), GOAL);
    n.accept(&s, 12);
    assert_eq!(n.body("goal"), accepted, "it can be accepted again");
}

#[test]
fn a_suggestion_whose_block_moved_on_comes_back_out_of_date() {
    let n = notes();
    let t = n.ask("steps", Some("the reader"), 1);
    let s = n.suggest(&t, "a reader", 2);
    let a = n.accept(&s, 10).action.unwrap();
    n.by_hand("Then the tests.", "Then the tests, by hand.");
    n.undo(a, 11).unwrap();
    assert_eq!(n.doc().suggestion(&s).unwrap().1.status, SuggestionStatus::Stale);
    assert_eq!(n.body("steps"), STEPS.replace("the tests.", "the tests, by hand."));
}

#[test]
fn other_suggestions_an_edit_made_old_wait_again_after_its_undo() {
    let n = notes();
    let t = n.ask("goal", None, 1);
    let s = n.suggest(&t, "Other.", 2);
    let a = n.edit("goal", "Mine.", 10).action.unwrap();
    let status = || n.doc().suggestion(&s).unwrap().1.status;
    assert_eq!(status(), SuggestionStatus::Stale);
    n.undo(a, 11).unwrap();
    assert_eq!(status(), SuggestionStatus::Proposed);
}

#[test]
fn only_effective_actions_of_the_person_can_be_undone() {
    let n = notes();
    n.pick("store", 0, 9);
    assert!(n.pick("store", 0, 10).action.is_none(), "the same choice again");
    assert!(n.edit("goal", GOAL, 10).action.is_none(), "the same words");
    assert!(n.revise("goal", "The agent's.", 11).action.is_none());
    let t = n.ask("goal", None, 12);
    let sent = Kind::Reply {
        thread: t.clone(),
        text: "And then?".into(),
        kind: folio_core::MessageKind::Question,
    };
    assert!(n.person(sent, 13).action.is_none(), "a sent message stays sent");
    let s = n.suggest(&t, "Other.", 14);
    assert!(n.person(Kind::Reject { suggestion: s }, 15).action.is_none());
    n.pick("sync", 0, 16);
    let done = n.person(Kind::Done { at: 17 }, 17);
    assert!(done.action.is_none());
}

#[test]
fn done_stops_an_undo_and_writes_nothing() {
    let n = notes();
    n.pick("store", 0, 10);
    let a = n.pick("sync", 0, 11).action.unwrap();
    n.person(Kind::Done { at: 12 }, 12);
    let before = n.text();
    assert!(matches!(n.undo(a, 13), Err(Stopped::Refused(e)) if e.rule() == "done"));
    assert_eq!(n.text(), before);
}

#[test]
fn undone_choices_take_back_only_their_own_rewrites() {
    let n = notes();
    let store = n.pick("store", 1, 10).action.unwrap();
    let sync = n.pick("sync", 1, 11).action.unwrap();
    assert_eq!(n.marked(), ["steps", "risks"]);
    let p = n.preview(&Revert::Undo(Box::new(store.clone()))).unwrap();
    assert_eq!(
        (p.rewrite, p.settled),
        (vec!["steps".to_string()], vec!["risks".to_string()])
    );
    n.undo(store, 12).unwrap();
    assert_eq!(n.marked(), ["steps"], "the other choice still asks for it");
    n.undo(sync, 13).unwrap();
    assert!(n.marked().is_empty());
}

#[test]
fn an_undone_closure_asks_for_no_rewrite_and_leaves_the_marks() {
    let n = notes();
    let picked = n.pick("store", 1, 10);
    assert_eq!(picked.events[0].rewrite, ["steps", "risks"]);
    let t = n.ask("store", None, 11);
    let closed = n.person(Kind::CloseThread { thread: t.clone() }, 12).action.unwrap();
    let causes = || folio::host::status::read(&n.paths()).rewrites;
    let before = (n.marked(), causes());
    let done = n.undo(closed, 13).unwrap();
    let [e] = &done.events[..] else {
        panic!("{:?}", done.events)
    };
    assert_eq!((e.event, e.action), (EventKind::Undo, Some(ActionKind::Close)));
    assert_eq!((e.block.as_deref(), e.thread.as_ref()), (Some("store"), Some(&t)));
    assert!(e.rewrite.is_empty(), "{:?}", e.rewrite);
    assert_eq!(n.log().last(), Some(e), "the agent reads the same");
    assert_eq!(before.0, ["steps", "risks"]);
    assert_eq!((n.marked(), causes()), before);
}

#[test]
fn an_undo_the_person_saw_is_not_done_over_a_newer_change() {
    let n = notes();
    let a = n.edit("goal", "Mine.", 10).action.unwrap();
    let r = Revert::Undo(Box::new(a));
    let seen = n.preview(&r).unwrap();
    n.by_hand("Mine.", "By hand.");
    let before = n.text();
    let out = revert::revert(&n.file(), &r, &seen, 11);
    assert!(matches!(out, Err(Stopped::Over(_))), "{out:?}");
    assert_eq!(n.text(), before);
}

#[test]
fn only_the_person_restores_and_undoes() {
    let n = notes();
    let a = n.edit("goal", "Mine.", 10).action.unwrap();
    let doc = n.doc();
    for by in [Author::Agent, Author::Daemon] {
        let kind = Kind::Undo {
            action: Box::new(a.clone()),
            settled: vec![],
        };
        let e = folio_core::apply(&doc, Op { by, kind }, &Policy::cm()).unwrap_err();
        assert_eq!(e.rule(), "rights");
    }
}

#[test]
fn an_undone_restore_takes_its_own_mark_and_leaves_the_ones_of_later_choices() {
    let n = notes();
    n.pick("store", 1, 10);
    n.revise("steps", "Make a folder.", 11);
    let back = || n.restore("steps", STEPS, 12).action.unwrap();
    let a = back();
    assert_eq!(n.marked(), ["steps", "risks"], "it was written for the first store");
    n.undo(a, 13).unwrap();
    assert_eq!(n.marked(), ["risks"]);
    let a = back();
    n.pick("sync", 1, 14);
    n.undo(a, 15).unwrap();
    assert_eq!(n.marked(), ["steps", "risks"]);
    let causes = folio::host::status::read(&n.paths()).rewrites["steps"].clone();
    assert_eq!(causes.into_iter().collect::<Vec<_>>(), ["sync"]);
}
