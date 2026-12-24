//! What waits in one document, as the window says it for the badge.

use folio_ui::{NotificationMode, Waits};

use crate::common::beside;
use crate::desk::{Away, open_decision, plan};

use NotificationMode::{All, Needed, Nothing};

#[test]
fn the_count_has_waiting_decisions_and_threads_with_new_answers() {
    let mut d = plan();
    d.blocks.push(open_decision("sync"));
    let mut w = Away::over(d, Needed);
    assert_eq!(w.desk.count(), 1, "it is said as the window opens");
    let t = w.ask("goal");
    w.after(0.0);
    assert_eq!(w.desk.count(), 1, "a question of the person waits for the agent");
    w.answer(&t);
    w.answer(&t);
    w.after(0.0);
    assert_eq!(w.desk.count(), 2, "two answers in one thread are one");
}

#[test]
fn ordinary_edits_do_not_count() {
    let mut w = Away::of(All);
    w.pick("store", 1);
    w.after(0.0);
    w.revise("schema", "One file for each note.");
    w.after(0.0);
    assert!(w.rt.state.unlooked() > 0);
    assert_eq!(w.desk.count(), 0);
}

#[test]
fn a_read_answer_a_closed_thread_and_a_choice_take_their_place_out() {
    let mut d = plan();
    d.blocks.push(open_decision("sync"));
    let mut w = Away::over(d, Needed);
    let (a, b) = (w.ask("goal"), w.ask("steps"));
    w.after(0.0);
    w.answer(&a);
    w.answer(&b);
    w.after(0.0);
    assert_eq!(w.desk.count(), 3);
    w.rt.window_focus(true);
    w.after(1.0);
    assert_eq!(w.desk.count(), 3, "to come to the window reads nothing");
    w.rt.update(|s, _| s.look_block("goal"));
    w.after(0.0);
    assert_eq!(w.desk.count(), 2);
    beside::close(&w.host, &b);
    w.after(0.0);
    assert_eq!(w.desk.count(), 1);
    w.rt.update(|s, _| s.pick("sync", 0));
    w.after(0.0);
    assert_eq!(w.desk.count(), 0);
    assert_eq!(w.desk.said().waits.last(), Some(&Waits::default()));
}

#[test]
fn it_is_said_once_for_each_change() {
    let mut w = Away::of(Needed);
    let n = w.desk.said().waits.len();
    for _ in 0..3 {
        w.edit(|_| {});
        w.after(1.0);
    }
    assert_eq!(w.desk.said().waits.len(), n);
}

#[test]
fn the_mode_nothing_counts_nothing_and_another_mode_counts_again() {
    let mut d = plan();
    d.blocks.push(open_decision("sync"));
    let mut w = Away::over(d, Needed);
    w.rt.update(|s, _| s.set_notification_mode(Nothing));
    w.after(0.0);
    assert_eq!(w.desk.count(), 0);
    // Another window changed it.
    w.desk.change(|s| s.mode = All);
    w.after(0.0);
    assert_eq!(w.desk.count(), 1);
}

#[test]
fn a_document_that_cannot_be_read_keeps_its_last_count() {
    let mut d = plan();
    d.blocks.push(open_decision("sync"));
    let mut w = Away::over(d, Needed);
    w.host.set_unreadable(Some("no such file"));
    w.after(1.0);
    assert_eq!(w.desk.count(), 1);
}
