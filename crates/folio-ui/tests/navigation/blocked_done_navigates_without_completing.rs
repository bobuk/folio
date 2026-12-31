//! What holds Done, and that nothing finishes while it does.

use folio_core::{Document, Kind, Policy};
use folio_ui::sample::{self, design};
use rstest::rstest;
use rune::{Key, Mods};

use crate::common::*;

/// The rows of the list, from the top.
fn rows(w: &Win) -> Vec<String> {
    let mut rows: Vec<_> = w.rt.elements().into_iter().collect();
    rows.retain(|e| e.key.as_deref().is_some_and(|k| k.starts_with("hold-")));
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.into_iter().filter_map(|e| e.key).collect()
}

/// Every kind of what holds Done, in the order of the page, and where it leads.
#[rstest]
#[case::standalone(Policy::standalone(), "Осталось 2", &["decision-r1", "block-store"])]
#[case::cm(
    Policy::cm(),
    "Осталось 4",
    &["decision-r1", "block-store", "thread-t0002", "thread-t0003"]
)]
fn a_blocked_done_leads_to_what_holds_it_and_finishes_after(
    #[case] policy: Policy,
    #[case] count: &str,
    #[case] want: &[&str],
) {
    let mut doc = sample::document();
    doc.blocks[2].rewrite = true;
    let mut w = navigated(doc, policy, NARROW);
    assert_eq!(w.words("remaining"), count);
    let shown = |w: &Win, key: &str| w.on_page(if key == "decision-r1" { "block-r1" } else { key });
    for go in [|w: &mut Win| w.press("done"), |w: &mut Win| w.cmd(Key::Command('d'))] {
        w.wheel(-20_000.0);
        go(&mut w);
        assert_eq!(w.focus().as_deref(), Some(want[0]));
        assert!(shown(&w, want[0]));
    }
    w.press("remaining");
    assert_eq!(rows(&w), want.iter().map(|k| format!("hold-{k}")).collect::<Vec<_>>());
    for key in want {
        w.press(&format!("hold-{key}"));
        assert_eq!(w.focus().as_deref(), Some(*key));
        assert!(shown(&w, key), "{key}");
        assert!(w.has("remaining-list"), "the list went away with a press in it");
    }
    assert!(w.host.applied().is_empty() && !w.host.document().done());
    // Everything is answered: Done is Done again.
    let mut doc = w.host.document();
    doc.blocks[2].rewrite = false;
    doc.threads.clear();
    assert!(!w.has("count"), "the first number is not played");
    w.host.set_document(doc);
    w.frames(3);
    // Fewer are left: the digit that differs goes down, and the new one comes from above.
    let ([_, old, ..], [_, new, ..]) = (w.drawn_at("count-old-0"), w.drawn_at("count-new-0"));
    assert!(new < old && w.shown("count-old-0") < 1.0, "{new} {old}");
    assert_eq!(w.words("count-new-0"), "1");
    w.ms(200);
    assert!(!w.has("count") && w.rests());
    assert_eq!(w.words("remaining"), "Осталось 1");
    person(
        &w,
        Kind::Pick {
            block: "r1".into(),
            option: 0,
            base: None,
        },
    );
    // The colour fills Done from the left, and a press on what just came still does nothing.
    w.frames(4);
    let (part, whole) = (w.drawn_at("done-fill"), w.drawn_at("done"));
    assert!(
        part[2] > 0.0 && part[2] < whole[2] && (part[0] - whole[0]).abs() < 1.0,
        "{part:?} {whole:?}"
    );
    w.tap("done");
    w.frames(12);
    assert!(
        !w.has("done-fill") && !w.host.document().done(),
        "an accidental press finished it"
    );
    w.settle();
    assert!(!w.has("remaining") && !w.has("remaining-list") && !w.has("nav-next"));
    w.press("done");
    assert!(w.host.document().done());
}

/// From 10 to 9: the room of the digit that goes stays as long as the digit does.
#[test]
fn a_digit_that_goes_away_does_not_cover_the_next_one() {
    let mut doc = design::held();
    doc.threads.clear();
    let mut w = navigated(doc.clone(), Policy::cm(), NARROW);
    assert_eq!(w.words("remaining"), "Осталось 10");
    doc.blocks.iter_mut().for_each(|b| b.rewrite &= b.id != "light-more");
    w.host.set_document(doc);
    w.frames(3);
    let (mut played, room) = (0, w.drawn_at("count-0")[2]);
    while w.has("count") {
        let ([x, _, width, _], [next, ..]) = (w.drawn_at("count-old-0"), w.drawn_at("count-1"));
        assert!(width > 0.0 && x + width <= next + 0.5, "{x} + {width} is past {next}");
        assert_eq!(w.drawn_at("count-0")[2], room, "the room of the digit changed");
        played += 1;
        assert!(played < 30, "the count does not end");
        w.frames(1);
    }
    assert!(played > 1, "the count is not played");
    assert_eq!(w.words("remaining"), "Осталось 9");
}

/// Fifteen things of all kinds: the list scrolls, and stays while the person goes through it.
#[test]
fn the_list_holds_fifteen_things_and_keeps_its_place_when_the_document_changes() {
    let size = (640.0, 520.0);
    let mut w = navigated(design::held(), Policy::cm(), size);
    assert_eq!(w.words("remaining"), format!("Осталось {}", design::HELD));
    w.press("remaining");
    let all = rows(&w);
    assert_eq!(all.len(), design::HELD);
    assert_eq!(w.focus().as_ref(), all.first(), "the list opens at its first row");
    inside(&w, "remaining-list", size);
    let [_, top, _, height] = w.rect("remaining-list");
    assert!(top + height <= w.top("remaining"), "the list is not above its button");
    let out = |w: &Win, key: &str| w.top(key) + w.rect(key)[3] > top + height;
    assert!(out(&w, all.last().unwrap()), "there is nothing to scroll");
    // The person's choice is full, what the agent owes is a ring; each says why in words.
    for (key, who, why) in [
        ("hold-decision-body", "you", "waits_scope"),
        ("hold-decision-floor", "you", "waits_irreversible"),
        ("hold-block-door-more", "agent", "rewrite_waits"),
        ("hold-thread-t0001", "agent", "waits_answer"),
    ] {
        assert!(w.words(key).ends_with(text_of(why)), "{key}: {}", w.words(key));
        let els = w.rt.elements();
        let e = els.iter().find(|e| e.key.as_deref() == Some(key)).unwrap();
        assert!(e.label.as_deref().is_some_and(|l| l.ends_with(text_of(who))), "{key}");
        let inside = format!("{}/", e.path);
        let dot = els
            .iter()
            .find(|d| d.path.starts_with(&inside) && d.rect[2] < 8.0)
            .unwrap();
        assert_eq!(dot.fill.a > 0.0, who == "you", "{key}");
    }
    // Down to the last row by the keys: it comes into view.
    for _ in 1..all.len() {
        w.key(Key::Tab, Mods::default());
    }
    assert_eq!(w.focus().as_ref(), all.last());
    assert!(!out(&w, all.last().unwrap()));
    let at = w.top(all.last().unwrap());
    // The agent answers one question: the rest keeps the focus and the place.
    let answer = |thread: u32| Kind::Answer {
        thread: tid(thread),
        to: None,
        text: "Да.".into(),
    };
    let mut doc = w.host.document();
    doc.blocks.iter_mut().for_each(|b| b.rewrite &= b.id != "light-more");
    w.host.set_document(doc);
    w.settle();
    assert_eq!(rows(&w).len(), design::HELD - 1);
    assert_eq!(w.focus().as_ref(), all.last());
    assert!((w.top(all.last().unwrap()) - at).abs() < 1.0, "the list jumped");
    agent(&w, answer(1));
    w.settle();
    assert!(!w.has("hold-thread-t0001") && w.has("remaining-list"));
    // Next goes on with the list open.
    w.shift_cmd('j');
    assert!(w.has("remaining-list"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("remaining-list"));
}

/// What the person came to goes away: no other row takes its place.
#[test]
fn a_row_whose_thing_went_leaves_no_other_row_chosen() {
    let mut w = navigated(design::held(), Policy::cm(), NARROW);
    w.press("remaining");
    w.press("hold-decision-colour");
    let chosen = |w: &Win| {
        let mut els = w.rt.elements();
        els.retain(|e| e.fill.a > 0.0 && e.key.as_deref().is_some_and(|k| k.starts_with("hold-")));
        els.into_iter().filter_map(|e| e.key).collect::<Vec<_>>()
    };
    assert_eq!(chosen(&w), ["hold-decision-colour"]);
    let mut doc = w.host.document();
    doc.blocks.retain(|b| b.id != "colour");
    w.host.set_document(doc);
    w.settle();
    assert!(w.has("remaining-list") && !w.has("hold-decision-colour"));
    assert_eq!(chosen(&w), Vec::<String>::new());
    assert!(w.host.applied().is_empty());
}

#[test]
fn done_of_an_empty_document_says_that_it_is_empty() {
    let mut w = navigated(Document::default(), Policy::standalone(), NARROW);
    w.cmd(Key::Command('d'));
    assert_eq!(w.words("notice-words"), text_of("empty_document"));
    inside(&w, "notice", NARROW);
    w.key(Key::Escape, Mods::default());
    w.press("done");
    assert!(w.has("notice") && w.host.applied().is_empty() && !w.host.document().done());
    // There is no list and no place to go to.
    assert_eq!(w.words("footer-empty"), text_of("footer_empty"));
    assert_eq!(w.words("empty-page"), text_of("empty_page"));
    assert!(!w.has("remaining") && !w.has("nav-next"));
}
