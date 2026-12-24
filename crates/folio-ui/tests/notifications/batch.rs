//! When a notification goes out, and what it says.

use folio_ui::{Lang, NotificationMode, Options};
use rstest::rstest;

use crate::common::beside;
use crate::desk::{Away, Desk, HIGH, plan};

use NotificationMode::{All, Needed, Nothing};

#[test]
fn events_of_two_seconds_from_the_first_one_go_out_together() {
    let mut w = Away::of(All);
    w.new_decision("one");
    w.after(0.0);
    w.after(1.0);
    w.new_decision("two");
    w.after(0.75);
    // 1.75 s after the first event; the second one did not move the end.
    assert!(w.desk.sent().is_empty());
    w.after(0.25);
    assert_eq!(w.desk.sent(), [["decision:one", "decision:two"]]);
    w.after(4.0);
    assert_eq!(w.desk.sent().len(), 1);
}

#[test]
fn an_event_at_the_very_end_begins_the_next_batch() {
    let mut w = Away::of(All);
    w.new_decision("one");
    w.after(0.0);
    w.after(1.5);
    w.new_decision("two");
    w.after(0.5);
    assert_eq!(w.desk.sent(), [["decision:one"]]);
    w.after(1.75);
    assert_eq!(w.desk.sent().len(), 1);
    w.after(0.25);
    assert_eq!(w.desk.sent(), [["decision:one"], ["decision:two"]]);
}

#[test]
fn the_window_wakes_by_itself_when_the_batch_ends() {
    let mut w = Away::of(All);
    w.new_decision("one");
    w.after(0.0);
    let due = w.rt.wake_deadline().expect("nothing wakes the window");
    assert!(due <= w.rt.clock() + 2.0);
}

#[test]
fn nothing_goes_out_while_the_person_is_at_the_window() {
    let mut w = Away::of(All);
    w.rt.window_focus(true);
    w.after(0.0);
    w.new_decision("one");
    w.flush();
    // And it is not told later either: the person had it before them.
    w.rt.window_focus(false);
    w.flush();
    assert!(w.desk.sent().is_empty());
}

#[test]
fn a_minimized_window_is_not_before_the_person_though_it_has_the_focus() {
    let mut w = Away::of(All);
    w.rt.window_focus(true);
    w.after(0.0);
    w.rt.set_live_visible(false);
    w.new_decision("one");
    w.flush();
    assert_eq!(w.desk.sent(), [["decision:one"]]);
}

#[test]
fn a_person_who_comes_back_cancels_the_batch() {
    let mut w = Away::of(All);
    w.new_decision("one");
    w.after(0.0);
    w.after(1.0);
    w.rt.window_focus(true);
    w.rt.window_focus(false);
    w.after(4.0);
    assert!(w.desk.sent().is_empty());
    // The next event has a batch of its own.
    w.new_decision("two");
    w.flush();
    assert_eq!(w.desk.sent(), [["decision:two"]]);
}

#[test]
fn a_batch_that_ends_while_the_document_cannot_be_read_waits_for_it() {
    let mut w = Away::of(All);
    let t = w.ask("goal");
    w.after(0.0);
    w.new_decision("one");
    w.new_decision("two");
    let m = w.answer(&t);
    w.after(0.0);
    w.after(1.0);
    w.host.set_unreadable(Some("half of the file is there"));
    w.after(1.0);
    w.after(5.0);
    assert!(w.desk.sent().is_empty(), "nobody knows what still is so");
    let next = w.rt.wake_deadline();
    assert!(next.is_none_or(|at| at > w.rt.clock()), "it wakes for nothing");
    // The person decides one of them in the meantime.
    w.pick("one", 0);
    w.host.set_unreadable(None);
    w.after(0.0);
    assert_eq!(
        w.desk.sent(),
        [["decision:two".to_owned(), format!("message:{}.2", m.thread)]]
    );
    w.after(4.0);
    assert_eq!(w.desk.sent().len(), 1, "once");
}

#[test]
fn a_person_who_comes_back_to_a_document_that_cannot_be_read_cancels_the_batch() {
    let mut w = Away::of(All);
    w.new_decision("one");
    w.after(0.0);
    w.host.set_unreadable(Some("half of the file is there"));
    w.after(3.0);
    w.rt.window_focus(true);
    w.after(0.0);
    w.rt.window_focus(false);
    w.host.set_unreadable(None);
    w.flush();
    assert!(w.desk.sent().is_empty());
}

#[test]
fn a_closed_window_sends_nothing_and_says_so_to_the_desk() {
    let mut w = Away::of(All);
    w.new_decision("one");
    w.after(0.0);
    let desk = w.desk.clone();
    drop(w);
    assert!(desk.sent().is_empty());
    assert_eq!(desk.said().closed, 1);
}

#[rstest]
#[case::nothing(Nothing, vec![])]
#[case::needed(Needed, vec![vec!["decision:sync".to_owned()]])]
fn the_mode_of_the_moment_of_delivery_counts(#[case] mode: NotificationMode, #[case] want: Vec<Vec<String>>) {
    let mut w = Away::of(All);
    w.pick("store", 1);
    w.after(0.0);
    w.revise("schema", "One file for each note.");
    w.new_decision("sync");
    w.after(0.0);
    w.desk.change(|s| s.mode = mode);
    w.after(2.0);
    assert_eq!(w.desk.sent(), want);
}

#[test]
fn what_is_over_by_the_end_of_the_batch_is_not_told() {
    let mut w = Away::of(All);
    let (a, b) = (w.ask("goal"), w.ask("steps"));
    w.after(0.0);
    w.answer(&a);
    let kept = w.answer(&b);
    w.new_decision("sync");
    w.after(0.0);
    beside::close(&w.host, &a);
    w.edit(|d| d.blocks.retain(|b| b.id != "sync"));
    w.after(2.0);
    assert_eq!(w.desk.sent(), [[format!("message:{}.2", kept.thread)]]);
}

#[test]
fn a_batch_of_which_nothing_is_left_is_not_sent() {
    let mut w = Away::of(All);
    w.new_decision("sync");
    w.after(0.0);
    w.edit(|d| d.blocks.retain(|b| b.id != "sync"));
    w.after(2.0);
    assert!(w.desk.sent().is_empty());
}

/// An answer, a decision and an edit at once, in a window in `lang`.
fn all_at_once(lang: Lang, title: Option<&str>) -> Desk {
    let mut d = plan();
    d.meta.title = title.map(str::to_owned);
    let desk = Desk::new(All);
    let host = folio_ui::MemoryHost::new(d, folio_core::Policy::standalone())
        .with_document_path("/made-up/secret-project/notes.md")
        .with_notifications(std::sync::Arc::new(desk.clone()));
    let options = Options {
        lang,
        ..Options::default()
    };
    let mut w = Away::open(host, desk, options, HIGH);
    let t = w.ask("goal");
    w.pick("store", 1);
    w.after(0.0);
    let m = w.host.document().thread(&t).unwrap().messages[0].id.clone();
    w.host.working(m, "reading a private note", 5);
    w.answer(&t);
    // An answer and a suggestion in one thread are one thing to look at.
    w.suggest(&t);
    w.new_decision("sync");
    w.revise("schema", "One file for each note.");
    w.revise("backup", "A copy of the folder.");
    w.flush();
    w.desk.clone()
}

#[rstest]
#[case::russian(Lang::Ru, "Ждут решения: 1 · Новые ответы: 1 · Готовые правки: 2")]
#[case::english(Lang::En, "Waiting decisions: 1 · New answers: 1 · Finished edits: 2")]
#[case::ukrainian(Lang::Uk, "Чекають рішення: 1 · Нові відповіді: 1 · Готові правки: 2")]
fn a_notification_has_the_title_and_counts_and_no_words_of_the_document(#[case] lang: Lang, #[case] body: &str) {
    let desk = all_at_once(lang, Some("Notes"));
    let said = desk.said();
    let [n] = &said.sent[..] else { panic!("{:?}", said.sent) };
    assert_eq!((n.title.as_str(), n.body.as_str()), ("Notes", body));
}

#[test]
fn a_document_with_no_title_goes_by_the_name_of_its_file_and_never_by_its_path() {
    let desk = all_at_once(Lang::En, None);
    assert_eq!(desk.said().sent[0].title, "notes.md");
}
