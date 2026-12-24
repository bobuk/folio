//! The way to what waits for the person.

use folio_core::{Content, Document, Kind, Op, Policy, apply};
use folio_ui::sample;
use rune::{Key, Mods};

use crate::common::*;

/// The sample with a suggestion in a closed thread and a decided one.
fn with_a_closed_thread() -> Document {
    let mut d = sample::document();
    let p = Policy::standalone();
    let base = d.block("goal").unwrap().content_version();
    let suggest = |t: u32, text: &str| {
        Op::agent(Kind::Suggest {
            thread: tid(t),
            id: None,
            to: None,
            base,
            text: text.into(),
        })
    };
    let reject = |d: &Document| Kind::Reject {
        suggestion: d.thread(&tid(1)).unwrap().suggestions[0].id.clone(),
    };
    d = apply(&d, suggest(1, "другим окном"), &p).unwrap().document;
    d = apply(&d, Op::person(reject(&d)), &p).unwrap().document;
    d = apply(&d, suggest(1, "своим окном"), &p).unwrap().document;
    let close = Op::person(Kind::CloseThread { thread: tid(1) });
    apply(&d, close, &p).unwrap().document
}

#[test]
fn next_visits_decisions_answers_and_suggestions_in_order_and_goes_round() {
    let mut w = navigated(sample::document(), Policy::standalone(), NARROW);
    let stops = ["msg-t0001.2", "decision-r1", "suggestion-s0001"];
    assert_eq!(w.words("nav-next"), "Дальше · 3");
    for (i, key) in stops.iter().enumerate() {
        w.shift_cmd('j');
        assert_eq!(w.focus().as_deref(), Some(*key));
        let show = if i == 1 { "block-r1" } else { key };
        assert!(w.on_page(show), "{key} is not on the page");
    }
    // The answer was looked at, so it is not a stop any more; the rest stays.
    assert_eq!(w.words("nav-next"), "Дальше · 2");
    w.press("nav-next");
    assert_eq!(w.focus().as_deref(), Some("decision-r1"));
    w.press("nav-next");
    assert_eq!(w.focus().as_deref(), Some("suggestion-s0001"));
    assert!(w.host.applied().is_empty(), "going there wrote to the document");
    // A decided suggestion is no stop.
    w.press("reject-s0001");
    w.shift_cmd('j');
    assert!(w.on_page("opt-r1-1"));
    w.press("opt-r1-1");
    w.shift_cmd('j');
    assert_eq!(w.words("notice-words"), text_of("nothing_waits"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("notice"));
}

#[test]
fn next_shows_a_suggestion_of_a_closed_thread_and_leaves_it_closed() {
    let mut w = navigated(with_a_closed_thread(), Policy::standalone(), NARROW);
    assert!(!w.has("suggestion-s0003"));
    w.shift_cmd('j');
    let at = w.focus().unwrap();
    assert!(at.starts_with("suggestion-"), "{at}");
    assert!(w.on_page(&at) && w.words(&at).contains("своим"), "{}", w.words(&at));
    assert!(w.host.document().thread(&tid(1)).unwrap().closed());
    assert!(w.host.applied().is_empty());
}

#[test]
fn next_starts_from_what_the_page_shows() {
    let mut w = navigated(sample::document(), Policy::standalone(), NARROW);
    w.wheel(-20_000.0);
    w.shift_cmd('j');
    assert_eq!(w.focus().as_deref(), Some("suggestion-s0001"));
    w.wheel(20_000.0);
    w.shift_cmd('j');
    assert_eq!(w.focus().as_deref(), Some("msg-t0001.2"), "not from the top again");
}

#[test]
fn a_proposed_suggestion_that_cannot_be_accepted_is_a_stop_and_says_why_and_a_stale_one_is_no_stop() {
    let mut w = navigated(sample::document(), Policy::standalone(), NARROW);
    // Another program wrote the block: nobody decided the suggestion, and its words are gone.
    let mut doc = w.host.document();
    doc.blocks[2].content = Content::Text {
        text: "Совсем другие слова.".into(),
    };
    w.host.set_document(doc);
    w.wheel(-20_000.0);
    w.shift_cmd('j');
    assert_eq!(w.focus().as_deref(), Some("suggestion-s0001"));
    assert!(w.has("why-s0001"));
    w.press("accept-s0001");
    assert!(w.host.applied().is_empty(), "accepted on other words");
    // folio's own edit makes it stale.
    let base = w.host.document().block("store").unwrap().content_version();
    person(
        &w,
        Kind::Edit {
            block: "store".into(),
            base: Some(base),
            text: "Ещё другие слова.".into(),
        },
    );
    w.settle();
    assert_eq!(w.words("nav-next"), "Дальше · 2");
    assert!(w.has("why-s0001"));
}

#[test]
fn a_place_that_went_gives_way_to_the_next_one() {
    let mut w = navigated(sample::document(), Policy::standalone(), NARROW);
    w.shift_cmd('j');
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
    w.shift_cmd('j');
    assert_eq!(w.focus().as_deref(), Some("suggestion-s0001"));
    w.shift_cmd('j');
    assert_eq!(w.focus().as_deref(), Some("decision-r0"));
}
