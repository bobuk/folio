//! What is news, in each mode, and what is not.

use folio_core::{Author, Content, Kind, MessageKind};
use folio_ui::{NotificationMode, Rewriting};
use rstest::rstest;

use crate::common::{beside, tid};
use crate::desk::{Away, open_decision, plan};

use NotificationMode::{All, Needed, Nothing};

/// What the agent does while the person is elsewhere, and the place it is told of.
type Deed = fn(&mut Away) -> String;

fn answers(w: &mut Away) -> String {
    let t = w.ask("goal");
    w.after(0.0);
    format!("message:{}.2", w.answer(&t).thread)
}

fn suggests(w: &mut Away) -> String {
    let t = w.ask("goal");
    w.after(0.0);
    format!("suggestion:{}", w.suggest(&t))
}

fn asks_for_a_decision(w: &mut Away) -> String {
    w.new_decision("sync");
    "decision:sync".into()
}

fn rewrites(w: &mut Away) -> String {
    w.pick("store", 1);
    w.after(0.0);
    w.revise("schema", "One small file for each note.");
    "edit:schema".into()
}

fn completes_without_an_edit(w: &mut Away) -> String {
    w.work("store", 10, None, &[]);
    w.after(0.0);
    w.work("store", 10, Some(20), &[]);
    "edit:store".into()
}

#[rstest]
#[case::an_answer(answers, [true, true, false])]
#[case::a_suggestion(suggests, [true, true, false])]
#[case::a_waiting_decision(asks_for_a_decision, [true, true, false])]
#[case::a_rewritten_block(rewrites, [true, false, false])]
#[case::a_choice_done_without_an_edit(completes_without_an_edit, [true, false, false])]
fn a_mode_tells_of_its_own_events(#[case] deed: Deed, #[case] told: [bool; 3]) {
    for (mode, told) in [All, Needed, Nothing].into_iter().zip(told) {
        let mut w = Away::of(mode);
        let place = deed(&mut w);
        w.flush();
        let want = if told { vec![vec![place]] } else { vec![] };
        assert_eq!(w.desk.sent(), want, "{mode:?}");
    }
}

#[test]
fn what_was_there_when_the_window_opened_is_no_news() {
    let mut d = plan();
    d.blocks.push(open_decision("sync"));
    let w = Away::over(d.clone(), All);
    let t = w.ask("goal");
    w.answer(&t);
    w.work("store", 10, Some(20), &[]);
    let mut again = Away::open(w.host.clone(), w.desk.clone(), Default::default(), crate::desk::HIGH);
    again.flush();
    assert!(w.desk.sent().is_empty());
}

#[test]
fn the_same_snapshot_again_is_no_news() {
    let mut w = Away::of(All);
    answers(&mut w);
    w.new_decision("sync");
    w.work("store", 10, Some(20), &[]);
    w.flush();
    assert_eq!(w.desk.sent().len(), 1);
    for _ in 0..3 {
        w.edit(|_| {});
        w.flush();
    }
    assert_eq!(w.desk.sent().len(), 1);
}

#[test]
fn a_document_that_could_not_be_read_is_compared_with_the_last_good_one() {
    let mut w = Away::of(All);
    let t = w.ask("goal");
    w.after(0.0);
    w.host.set_unreadable(Some("half of the file is there"));
    w.flush();
    assert!(w.desk.sent().is_empty(), "a failure is no news");
    // Everything comes back, with one answer more.
    let m = w.answer(&t);
    w.after(0.0);
    w.host.set_unreadable(None);
    w.flush();
    assert_eq!(w.desk.sent(), [[format!("message:{}.2", m.thread)]]);
}

#[test]
fn a_window_that_opened_on_a_failure_takes_the_first_good_snapshot_in_silence() {
    let mut d = plan();
    d.blocks.push(open_decision("sync"));
    let fail = |h: folio_ui::MemoryHost| {
        h.set_unreadable(Some("no such file"));
        h
    };
    let mut w = Away::with(fail, d, All, crate::desk::HIGH);
    w.host.set_unreadable(None);
    w.flush();
    assert!(w.desk.sent().is_empty());
    assert_eq!(w.desk.count(), 1);
    w.new_decision("later");
    w.flush();
    assert_eq!(w.desk.sent(), [["decision:later"]]);
}

#[test]
fn what_the_person_does_is_no_news() {
    let mut w = Away::of(All);
    let t = w.ask("goal");
    w.person(Kind::Reply {
        thread: t.clone(),
        text: "And where?".into(),
        kind: MessageKind::Question,
    });
    w.pick("store", 1);
    w.after(0.0);
    // Their own words in a block that waits for the agent.
    w.person(Kind::Edit {
        block: "schema".into(),
        base: None,
        text: "I wrote it myself.".into(),
    });
    // A decision of theirs, a question they changed, and an answer they took back.
    w.edit(|d| {
        let mut b = open_decision("sync");
        b.author = Author::Person;
        d.blocks.push(b);
        let store = d.blocks.iter_mut().find(|b| b.id == "store").unwrap();
        let Content::Decision(q) = &mut store.content else {
            unreachable!()
        };
        (q.chosen, q.confirmed_at) = (None, None);
        store.author = Author::Agent;
        store.seen = true;
    });
    beside::close(&w.host, &t);
    w.flush();
    assert!(w.desk.sent().is_empty(), "{:?}", w.desk.sent());
}

#[test]
fn work_on_the_way_and_its_end_by_time_are_no_news() {
    let mut w = Away::of(All);
    let t = w.ask("goal");
    let m = w.host.document().thread(&t).unwrap().messages[0].id.clone();
    w.host.working(m, "reading a private note", 5);
    w.host.agent_seen(6);
    w.work("store", 10, None, &["schema", "backup"]);
    w.flush();
    w.host.set_agent(|a| {
        let p = a.picks.get_mut("store").unwrap();
        p.work = Some(Rewriting {
            blocks: vec!["schema".into()],
            note: "half".into(),
            at: 11,
        });
        p.needs = vec!["backup".into()];
    });
    w.flush();
    w.host.set_agent(|a| {
        a.working.clear();
        a.last_seen = None;
        a.stopped = true;
        a.picks.get_mut("store").unwrap().work = None;
    });
    w.flush();
    assert!(w.desk.sent().is_empty());
}

#[test]
fn a_reply_to_an_instruction_is_no_answer_to_a_question() {
    let mut w = Away::of(All);
    let t = w.ask("goal");
    w.answer(&t);
    w.flush();
    w.instruct(&t);
    w.after(0.0);
    w.answer(&t);
    w.flush();
    assert_eq!(w.desk.sent().len(), 1);
}

#[rstest]
#[case::the_question(|d: &mut folio_core::Decision| d.question = "Where now?".into(), true)]
#[case::an_option(|d: &mut folio_core::Decision| d.options[0].text = "Two files".into(), true)]
#[case::the_reason(|d: &mut folio_core::Decision| d.reason = "It is fast.".into(), false)]
fn a_waiting_decision_is_news_again_when_it_asks_something_else(
    #[case] change: fn(&mut folio_core::Decision),
    #[case] told: bool,
) {
    let mut d = plan();
    d.blocks.push(open_decision("sync"));
    let mut w = Away::over(d, Needed);
    w.edit(|d| {
        let b = d.blocks.iter_mut().find(|b| b.id == "sync").unwrap();
        b.seen = false;
        let Content::Decision(q) = &mut b.content else {
            unreachable!()
        };
        change(q);
    });
    w.flush();
    let want: Vec<Vec<String>> = if told {
        vec![vec!["decision:sync".into()]]
    } else {
        vec![]
    };
    assert_eq!(w.desk.sent(), want);
}

#[test]
fn a_choice_that_is_done_says_nothing_after_its_revisions() {
    let mut w = Away::of(All);
    w.pick("store", 1);
    w.work("store", 10, None, &["schema", "backup"]);
    w.after(0.0);
    w.revise("schema", "One file for each note.");
    w.work("store", 10, None, &["backup"]);
    w.flush();
    w.revise("backup", "A copy of the folder.");
    w.work("store", 10, Some(20), &[]);
    w.flush();
    assert_eq!(w.desk.sent(), [["edit:schema"], ["edit:backup"]]);
    // The next choice of the same decision is news of its own.
    w.work("store", 30, None, &[]);
    w.flush();
    w.work("store", 30, Some(40), &[]);
    w.flush();
    assert_eq!(w.desk.sent().last().unwrap(), &["edit:store"]);
}

#[test]
fn a_finished_choice_that_comes_back_is_no_news() {
    let mut w = Away::of(All);
    w.work("store", 30, None, &[]);
    w.after(0.0);
    // The person took their last choice back: an older one, done long ago, is the current one.
    w.work("store", 10, Some(20), &[]);
    w.flush();
    // The status went for a moment and came back.
    w.host.set_agent(|a| a.picks.clear());
    w.flush();
    w.work("store", 10, Some(20), &[]);
    w.flush();
    assert!(w.desk.sent().is_empty());
}

#[test]
fn a_closed_thread_tells_nothing() {
    let mut w = Away::of(All);
    let t = w.ask("goal");
    w.after(0.0);
    w.answer(&t);
    beside::close(&w.host, &t);
    w.flush();
    assert_eq!(t, tid(1));
    assert!(w.desk.sent().is_empty());
}
