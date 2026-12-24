//! Where a press on a notification leads.

use folio_core::{MessageKind, ThreadId};
use folio_ui::{Editor, NotificationMode};
use rstest::rstest;
use rune::TextEdit;

use crate::common::beside;
use crate::desk::{Away, LOW, plan};

use NotificationMode::{All, Needed};

fn low() -> Away {
    Away::with(|h| h, plan(), All, LOW)
}

/// The key of the element with the keyboard.
fn focus(w: &mut Away) -> Option<String> {
    let mut out = None;
    w.rt.update(|_, tx| out = tx.focused().map(str::to_owned));
    out
}

fn shows(w: &Away, key: &str) -> bool {
    let els = w.rt.elements();
    let rect = |k: &str| els.iter().find(|e| e.key.as_deref() == Some(k)).map(|e| e.rect);
    let (Some(page), Some(at)) = (rect("page"), rect(key)) else {
        return false;
    };
    at[1] >= page[1] - 1.0 && at[1] < page[1] + page[3]
}

fn pressed(w: &mut Away, targets: &[&str]) {
    w.desk.press(targets);
    w.after(0.0);
    w.after(2.0);
    w.after(2.0);
}

#[test]
fn a_press_scrolls_to_the_place_and_brings_the_window_to_the_front() {
    let mut w = low();
    w.new_decision("sync");
    w.flush();
    assert!(!shows(&w, "block-sync"), "the place is on the screen already");
    let places = w.desk.sent().remove(0);
    w.desk.press(&places.iter().map(String::as_str).collect::<Vec<_>>());
    w.after(0.0);
    assert!(w.rt.elements().iter().any(|e| e.key.as_deref() == Some("block-sync")));
    w.after(2.0);
    w.after(2.0);
    assert!(shows(&w, "block-sync"));
    assert_eq!(focus(&mut w).as_deref(), Some("decision-sync"));
}

/// A decision, two answers and an edit, told in any order.
#[rstest]
#[case::a_decision_first(&["edit:schema", "message:{b}", "message:{a}", "decision:sync"], "decision-sync")]
#[case::then_the_first_answer_of_the_page(&["edit:schema", "message:{b}", "message:{a}"], "msg-{a}")]
#[case::then_an_edit(&["edit:backup", "edit:schema"], "block-schema")]
#[case::a_place_that_is_gone_is_passed_over(&["decision:gone", "edit:schema"], "block-schema")]
#[case::a_decision_that_is_made_is_passed_over(&["decision:store", "edit:schema"], "block-schema")]
fn a_press_leads_to_what_needs_the_person_most(#[case] targets: &[&str], #[case] want: &str) {
    let mut w = low();
    // Asked in the other order than the page has them.
    let (b, a) = (w.ask("steps"), w.ask("goal"));
    w.after(0.0);
    let (b, a) = (String::from(w.answer(&b)), String::from(w.answer(&a)));
    w.new_decision("sync");
    let fill = |t: &str| t.replace("{a}", &a).replace("{b}", &b);
    let targets: Vec<String> = targets.iter().map(|t| fill(t)).collect();
    pressed(&mut w, &targets.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(focus(&mut w), Some(fill(want)));
}

#[test]
fn with_no_place_left_the_document_opens_where_it_was() {
    let mut w = low();
    let t = w.ask("goal");
    w.after(0.0);
    let m = w.answer(&t);
    beside::close(&w.host, &t);
    let before = focus(&mut w);
    pressed(&mut w, &["decision:gone", &format!("message:{}", String::from(m))]);
    assert_eq!(focus(&mut w), before);
    assert!(!w.has("notice"));
}

#[test]
fn an_answer_the_person_was_led_to_is_read() {
    let mut w = low();
    let t = w.ask("steps");
    w.after(0.0);
    let m = w.answer(&t);
    w.after(0.0);
    assert_eq!(w.desk.count(), 1);
    pressed(&mut w, &[&format!("message:{}", String::from(m))]);
    assert_eq!(w.desk.count(), 0);
}

#[test]
fn a_press_keeps_what_the_person_was_typing() {
    let mut w = low();
    let t: ThreadId = w.ask("steps");
    w.after(0.0);
    w.answer(&t);
    w.new_decision("sync");
    w.after(0.0);
    let thread = t.clone();
    w.rt.update(move |s, tx| {
        s.replies.insert(thread.clone(), TextEdit::new("half of a rep"));
        s.reply_kinds.insert(thread, MessageKind::Instruction);
        s.ask_block("goal", tx);
        s.composer.as_mut().unwrap().edit = TextEdit::new("half of a question");
    });
    w.after(1.0);
    pressed(&mut w, &["decision:sync"]);
    assert_eq!(focus(&mut w).as_deref(), Some("decision-sync"));
    let s = &w.rt.state;
    assert_eq!(s.replies[&t].text, "half of a rep");
    assert_eq!(s.kind_of_field(Some(&t)), MessageKind::Instruction);
    assert_eq!(s.composer.as_ref().unwrap().edit.text, "half of a question");
    let _: &Option<Editor> = &s.editor;
}

#[test]
fn a_press_that_opened_the_window_leads_there_once_the_page_is_drawn() {
    let first = low();
    first.new_decision("sync");
    let places = vec!["decision:sync".parse().unwrap()];
    first.desk.said().pressed = Some(places);
    let mut w = Away::open(first.host.clone(), first.desk.clone(), Default::default(), LOW);
    w.after(1.0);
    w.after(1.0);
    w.after(1.0);
    assert_eq!(focus(&mut w).as_deref(), Some("decision-sync"));
    assert!(shows(&w, "block-sync"));
}

#[test]
fn a_press_while_the_document_cannot_be_read_waits_for_it() {
    let mut w = low();
    w.new_decision("sync");
    w.after(0.0);
    w.host.set_unreadable(Some("half of the file is there"));
    pressed(&mut w, &["decision:sync"]);
    w.host.set_unreadable(None);
    w.after(0.0);
    w.after(2.0);
    assert_eq!(focus(&mut w).as_deref(), Some("decision-sync"));
}

#[test]
fn a_press_ends_the_batch_that_waits() {
    let mut w = Away::of(Needed);
    w.new_decision("one");
    w.flush();
    w.new_decision("two");
    w.after(0.0);
    pressed(&mut w, &["decision:one"]);
    assert_eq!(w.desk.sent().len(), 1);
}
