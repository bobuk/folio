//! The words of the page itself stay as they are for the person: they select them, ask about them
//! and follow their links, also with the comparison open.

use folio_core::{Kind, PartKind};
use rune::{Key, Mods};

use super::*;

/// The key of the changed words.
fn key() -> String {
    format!("part-{}-0-d", PartKind::OptionText)
}

fn changed_decision() -> Win {
    let options = |text| [("files", text), ("base", "One file.")];
    let was = doc(vec![decision(
        "d",
        "Where do notes live?",
        &options("Plain text here."),
        "",
    )]);
    let now = doc(vec![decision(
        "d",
        "Where do notes live?",
        &options("Plain Markdown here."),
        "",
    )]);
    opened(&was, &now)
}

#[test]
fn a_question_on_changed_words_of_an_option_is_asked_with_the_comparison_open() {
    for open in [false, true] {
        let mut w = changed_decision();
        if open {
            tap(&mut w, "mark-d");
        }
        pick(&mut w, &key(), "Markdown");
        w.key(Key::Tab, Mods::default());
        w.type_text("why this?");
        w.press("ask-send");
        let Some(folio_core::Op {
            kind: Kind::AskPart { block, words, .. },
            ..
        }) = w.last_op()
        else {
            panic!("{:?}", w.last_op());
        };
        assert_eq!((block.as_str(), words.part), ("d", PartKind::OptionText));
        let d = w.host.document();
        assert_eq!(d.threads[0].anchor.quote, "Markdown");
        assert_eq!(w.has("compare-d"), open);
    }
}

/// Drags the pointer over `words` in the text drawn inside `key`, as a hand does.
fn pick(w: &mut Win, key: &str, words: &str) {
    w.settle();
    let els = w.rt.elements();
    let mine = els.iter().filter(|e| e.role != "mark" && e.path.contains(key));
    let mut texts = mine.filter_map(|e| Some((e.path.clone(), e.rect, e.text.clone()?.find(words)?)));
    let (path, [x, y, width, _], from) = texts.next().unwrap_or_else(|| panic!("no `{words}` in `{key}`"));
    let y = y + 6.0;
    let spot = |at: usize| {
        let row = (0..width as usize).map(|i| x + i as f32);
        let hits: Vec<f32> = row
            .filter(|&px| w.rt.text_offset_at(&path, px, y) == Some(at))
            .collect();
        hits[hits.len() / 2]
    };
    let (from, to) = (spot(from), spot(from + words.len()));
    w.rt.pointer_move(from, y);
    w.rt.pointer_down(from, y);
    for k in [0.3, 0.6, 1.0] {
        w.rt.pointer_move(from + (to - from) * k, y);
        frame(w, 0.02);
    }
    w.rt.pointer_up(to, y);
    frame(w, 0.05);
    frame(w, 0.05);
}

#[test]
fn a_selection_of_live_words_stays_when_the_change_is_read() {
    let was = doc(vec![text_block("a", "Some old words to pick.")]);
    let now = doc(vec![text_block("a", "Some new words to pick.")]);
    let mut w = opened(&was, &now);
    pick(&mut w, "md-a", "new words");
    let quote = |w: &Win| w.rt.state.composer.as_ref().map(|c| c.anchor.quote.clone());
    assert_eq!(quote(&w).as_deref(), Some("new words"));
    assert_eq!(unread(&w), ["a"]);
    pass(&mut w, 1.5);
    assert_eq!(unread(&w), [""; 0]);
    assert!(!w.has("mark-a"));
    assert_eq!(quote(&w).as_deref(), Some("new words"));
    assert_eq!(w.copied().as_deref(), Some("new words"));
}

#[test]
fn a_link_among_changed_words_opens() {
    let was = doc(vec![text_block("a", "See the page.")]);
    let now = doc(vec![text_block("a", "[See the new page](https://example.com/new)")]);
    let mut w = opened(&was, &now);
    tap(&mut w, "mark-a");
    w.settle();
    let [x, y, _, h] = w.rect("md-a");
    w.rt.pointer_move(x + 20.0, y + h / 2.0);
    w.rt.pointer_down(x + 20.0, y + h / 2.0);
    w.rt.pointer_up(x + 20.0, y + h / 2.0);
    w.settle();
    assert_eq!(w.rt.take_url_requests(), ["https://example.com/new"]);
}

#[test]
fn the_mark_is_a_control_for_the_keyboard() {
    let was = doc(vec![text_block("a", "old")]);
    let mut w = opened(&was, &doc(vec![text_block("a", "new")]));
    w.rt.update(|_, tx| tx.focus("mark-a", true));
    w.settle();
    w.key(Key::Enter, Mods::default());
    assert!(w.has("compare-a"));
    w.key(Key::Enter, Mods::default());
    assert!(!w.has("compare-a"));
}
