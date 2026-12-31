//! The words of the page itself stay as they are for the person: they select them, ask about them
//! and follow their links, also with the comparison open.

use folio_core::{Kind, PartKind};
use rstest::rstest;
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
    assert_eq!(w.rt.selected_text().as_deref(), Some("new words"));
    assert_eq!(unread(&w), ["a"]);
    pass(&mut w, 1.5);
    assert_eq!(unread(&w), [""; 0]);
    assert!(!w.has("mark-a"));
    assert_eq!(w.copied().as_deref(), Some("new words"));
    w.comment();
    let c = w.rt.state.composer.as_ref();
    assert_eq!(c.map(|c| c.anchor.quote.as_str()), Some("new words"));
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

/// A block written anew: a line, or a page of words.
#[rstest]
#[case::short("Three new words.")]
#[case::long(&"Many more new words of a long block. ".repeat(60))]
fn the_words_the_agent_wrote_come_in_one_wave_of_half_a_second_and_can_be_copied_at_once(#[case] text: &str) {
    let text = text.trim();
    let host = MemoryHost::new(
        doc(vec![text_block("a", "Old."), text_block("b", "Below.")]),
        Policy::standalone(),
    );
    let mut w = open(host.clone(), None, SIZE);
    w.settle();
    assert!(w.rests(), "what is there at first is not played");
    let new = doc(vec![text_block("a", text), text_block("b", "Below.")]);
    host.set_document(new.clone());
    w.frames(1);
    assert_eq!(said(&w, "md-a"), text, "the whole text is there in the first frame");
    w.rt.update(|_, tx| tx.select_all_text("md-a"));
    w.frames(1);
    assert_eq!(w.rt.selected_text().as_deref(), Some(text), "and can be selected");
    w.rt.update(|_, tx| tx.clear_text_selection());
    let whole = w.rect("md-a");

    w.ms(330);
    let late = w.pixels("md-a");
    assert_eq!(w.rect("md-a"), whole, "the words have their place from the start");
    w.ms(250);
    let end = w.pixels("md-a");
    assert_ne!(late, end, "the last words come at the end of the half second");
    assert!(w.rests());
    w.ms(300);
    assert!(w.pixels("md-a") == end, "it is over");
    // The same document again, and a change of another block: nothing is played twice.
    host.set_document(new);
    w.frames(3);
    assert!(w.rests() && w.pixels("md-a") == end);
}
