//! The way to what holds Done: Next and ⇧⌘J visit what the list has, and nothing else.

use folio_core::{DocState, Document, Kind, MessageKind, Policy};
use folio_ui::sample::{self, design};
use rune::{Key, Mods};

use crate::common::*;

/// The sample by CM's rules, where unanswered questions hold Done, with a block to rewrite.
fn mixed() -> Document {
    let mut d = sample::document();
    d.blocks[2].rewrite = true;
    d
}

/// Every kind of what holds Done in [`mixed`], from the top of the page.
const STOPS: [&str; 4] = ["decision-r1", "block-store", "thread-t0002", "thread-t0003"];

#[test]
fn next_visits_all_kinds_in_the_order_of_the_page_and_goes_round() {
    let mut w = navigated(mixed(), Policy::cm(), NARROW);
    assert_eq!(w.words("nav-next"), text_of("next"));
    for key in STOPS.iter().chain(&STOPS[..1]) {
        w.shift_cmd('j');
        assert_eq!(w.focus().as_deref(), Some(*key));
        let show = if *key == "decision-r1" { "block-r1" } else { key };
        assert!(w.on_page(show), "{key} is not on the page");
    }
    w.press("nav-next");
    assert_eq!(w.focus().as_deref(), Some(STOPS[1]));
    assert!(w.host.applied().is_empty(), "going there wrote to the document");
}

/// What is only new or proposed holds nothing where the policy says so.
#[test]
fn an_answer_and_a_suggestion_are_no_stops_where_they_hold_nothing() {
    let mut w = navigated(sample::document(), Policy::standalone(), NARROW);
    assert_eq!(w.words("remaining"), "Осталось 1");
    for _ in 0..2 {
        w.shift_cmd('j');
        assert_eq!(w.focus().as_deref(), Some("decision-r1"));
    }
    w.press("opt-r1-1");
    w.shift_cmd('j');
    assert_eq!(w.words("notice-words"), text_of("nothing_waits"));
    assert!(w.has("suggestion-s0001") && !w.has("nav-next"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("notice"));
}

#[test]
fn next_starts_from_what_the_page_shows() {
    let mut w = navigated(mixed(), Policy::cm(), NARROW);
    w.wheel(-20_000.0);
    w.shift_cmd('j');
    assert_eq!(w.focus().as_deref(), Some("block-store"), "it is still on the page");
    w.wheel(20_000.0);
    w.shift_cmd('j');
    assert_eq!(w.focus().as_deref(), Some("decision-r1"), "not from the top again");
}

#[test]
fn a_new_thing_on_the_way_is_a_stop_and_an_answered_one_is_not() {
    let mut w = navigated(mixed(), Policy::cm(), NARROW);
    w.shift_cmd('j');
    assert_eq!(w.focus().as_deref(), Some("decision-r1"));
    // The agent rewrites the block after it, and the person asks about the goal once more.
    let mut doc = w.host.document();
    doc.blocks[2].rewrite = false;
    w.host.set_document(doc);
    person(
        &w,
        Kind::Ask {
            thread: None,
            block: "goal".into(),
            range: None,
            text: "А зачем?".into(),
            kind: MessageKind::Question,
        },
    );
    w.settle();
    for key in ["thread-t0002", "thread-t0003", "thread-t0004", "decision-r1"] {
        w.shift_cmd('j');
        assert_eq!(w.focus().as_deref(), Some(key));
    }
}

#[test]
fn a_place_that_went_gives_way_to_the_next_one() {
    let mut w = navigated(mixed(), Policy::cm(), NARROW);
    w.shift_cmd('j');
    assert_eq!(w.focus().as_deref(), Some("decision-r1"));
    // The decision goes, and another one comes before everything: it is not «the next».
    let mut doc = w.host.document();
    let mut first = doc.blocks.remove(1);
    first.id = "r0".into();
    doc.blocks.insert(0, first);
    w.host.set_document(doc);
    w.settle();
    assert!(w.has("decision-r0") && !w.has("decision-r1"));
    for key in ["block-store", "thread-t0002", "thread-t0003", "decision-r0"] {
        w.shift_cmd('j');
        assert_eq!(w.focus().as_deref(), Some(key));
    }
}

/// A finished document holds nothing, also when one of its decisions was never answered.
#[test]
fn a_finished_document_has_no_stops() {
    let mut doc = design::waiting();
    doc.meta.done_at = Some(1);
    doc.meta.state = DocState::Done;
    let mut w = navigated(doc, Policy::standalone(), NARROW);
    assert!(w.has("reopen") && !w.has("remaining"));
    w.shift_cmd('j');
    assert!(!w.focus().is_some_and(|k| k.starts_with("decision-")));
}
