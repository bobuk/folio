//! What counts as the agent's reaction to an action, and an undo after one: the person sees the
//! exact result first, and what the agent did meanwhile stays.

use folio::host::{Because, Reader, revert};
use folio_core::{Action, Kind, Op, Preview, Reaction, Revert, Stopped};

use crate::common::notes::*;

fn undo(a: &Action) -> Revert {
    Revert::Undo(Box::new(a.clone()))
}

fn because(block: &str, choice: &str) -> Because {
    Because {
        decision: Some((block.into(), choice.into())),
        ..Because::default()
    }
}

impl Notes {
    fn seen(&self, a: &Action) -> Preview {
        self.preview(&undo(a)).unwrap()
    }
}

#[test]
fn a_reader_that_took_the_event_did_not_react() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    let mut r = Reader::wait(&n.file(), None);
    let found = r.poll(11).unwrap();
    found.iter().for_each(|e| r.delivered(e).unwrap());
    r.stop(12).unwrap();
    assert_eq!(found.last().unwrap().id, a.id);
    assert!(!n.seen(&a).asks());
}

#[test]
fn seeing_working_and_finishing_are_three_reactions() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    n.working("store", a.id, false, 11).unwrap();
    assert_eq!(n.seen(&a).reactions, [Reaction::Seen, Reaction::Working(String::new())]);
    n.working("store", a.id, true, 12).unwrap();
    assert_eq!(n.seen(&a).reactions, [Reaction::Seen, Reaction::Finished]);
    // A later choice does not hide what the agent said about this one.
    let later = n.pick("store", 0, 13).action.unwrap();
    assert!(!n.seen(&later).asks());
    n.undo(later, 14).unwrap();
    assert_eq!(n.seen(&a).reactions, [Reaction::Seen, Reaction::Finished]);
}

#[test]
fn a_reply_and_a_report_after_the_action_are_reactions_and_stay() {
    use folio_core::{MessageKind, Report, ReportOutcome};
    let n = notes();
    let t = n.ask("goal", None, 1);
    n.answer(&t, "An old answer.", 2);
    let a = n.edit("goal", "Mine.", 10).action.unwrap();
    assert!(!n.seen(&a).asks(), "it answered before");
    n.answer(&t, "I see your words.", 11);
    let [Reaction::Replied(id)] = &n.seen(&a).reactions[..] else {
        panic!("{:?}", n.seen(&a));
    };
    let id = id.clone();
    n.undo(a, 12).unwrap();
    let doc = n.doc();
    assert_eq!(doc.thread(&t).unwrap().message(&id).unwrap().text, "I see your words.");

    let told = Kind::Reply {
        thread: t.clone(),
        text: "Name the folder.".into(),
        kind: MessageKind::Instruction,
    };
    n.person(told, 20);
    let message = n.doc().thread(&t).unwrap().messages.last().unwrap().id.clone();
    let closed = n.person(Kind::CloseThread { thread: t.clone() }, 21).action.unwrap();
    assert!(!n.seen(&closed).asks());
    let report = Report {
        outcome: ReportOutcome::Completed,
        text: "Named it.".into(),
    };
    let kind = Kind::Report {
        message: message.clone(),
        activation: 1,
        report,
    };
    n.apply(Op::agent(kind), 22);
    assert_eq!(n.seen(&closed).reactions, [Reaction::Replied(message)]);
    n.undo(closed, 23).unwrap();
    let doc = n.doc();
    let thread = doc.thread(&t).unwrap();
    assert!(!thread.closed() && thread.messages.len() == 4);
}

#[test]
fn a_rewritten_dependent_stays_and_is_asked_for_again() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    n.revise_for("steps", "Make a folder.", &because("store", "b"), 11)
        .unwrap();
    let p = n.seen(&a);
    assert_eq!(p.reactions, [Reaction::Edited("steps".into())]);
    let kept: Vec<_> = p
        .kept
        .iter()
        .map(|k| (k.block.as_str(), words(k.now.as_ref().unwrap())))
        .collect();
    assert_eq!(kept, [("steps", "Make a folder.".to_string())]);
    assert!(words(p.kept[0].was.as_ref().unwrap()).starts_with("Write the reader."));
    assert_eq!(
        (p.rewrite, p.settled),
        (vec!["steps".to_string()], vec!["risks".to_string()])
    );

    let before = (n.text(), n.sidecars());
    n.seen(&a);
    assert_eq!(
        (n.text(), n.sidecars()),
        before,
        "a look that was cancelled wrote something"
    );

    n.undo(a, 12).unwrap();
    assert_eq!(n.body("store"), "Where do notes live? [a]");
    assert_eq!(n.body("steps"), "Make a folder.");
    assert_eq!(n.marked(), ["steps"], "it was written for the undone choice");
}

#[test]
fn a_block_changed_for_the_choice_counts_even_when_it_does_not_depend_on_it() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    n.revise("goal", "The agent's own idea.", 11);
    assert!(!n.seen(&a).asks(), "an edit of its own is no reaction");
    n.revise_for("goal", "Keep files.", &because("store", "b"), 12).unwrap();
    let p = n.seen(&a);
    assert_eq!(p.reactions, [Reaction::Edited("goal".into())]);
    n.undo(a, 13).unwrap();
    assert_eq!(n.body("goal"), "Keep files.");
}

#[test]
fn the_first_reaction_after_the_look_needs_a_look_of_its_own() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    let seen = n.seen(&a);
    n.working("store", a.id, false, 11).unwrap();
    let before = n.text();
    let Err(Stopped::Moved(now)) = revert::revert(&n.file(), &undo(&a), &seen, 12) else {
        panic!("the agent had begun, and nobody asked the person");
    };
    assert_eq!(n.text(), before);
    // More of the agent's words change no result: the person's yes holds.
    n.working("store", a.id, true, 13).unwrap();
    let moved = revert::revert(&n.file(), &undo(&a), &now, 14);
    assert!(
        matches!(moved, Err(Stopped::Moved(_))),
        "the marks it took are another result"
    );
    let now = n.seen(&a);
    n.working("store", a.id, true, 15).unwrap();
    revert::revert(&n.file(), &undo(&a), &now, 16).unwrap();
    assert_eq!(n.body("store"), "Where do notes live? [a]");
}

#[test]
fn a_dependent_rewritten_after_the_look_is_shown_before_the_undo() {
    let n = notes();
    let a = n.pick("store", 1, 10).action.unwrap();
    n.working("store", a.id, false, 11).unwrap();
    let seen = n.seen(&a);
    n.revise("steps", "Make a folder.", 12);
    let Err(Stopped::Moved(now)) = revert::revert(&n.file(), &undo(&a), &seen, 13) else {
        panic!("the person did not see this");
    };
    assert_eq!(now.kept.len(), 1);
    assert_eq!(n.body("store"), "Where do notes live? [b]");
}
