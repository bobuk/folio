//! Selected words can be copied (SPEC §7): a selection stays when its question opens, over one
//! block or several, and nothing is asked before the person sends it.

mod common;

use common::*;
use folio_core::{Document, Policy};
use folio_ui::MemoryHost;
use rune::{Key, Mods};

const FIRST: &str = "The blue kettle holds seven cups.";
const SECOND: &str = "Green leaves stay in a tin.";

fn doc() -> Document {
    Document {
        blocks: vec![
            text_block("one", FIRST),
            text_block("two", SECOND),
            text_block("three", "Pour it slowly."),
        ],
        ..Document::default()
    }
}

fn window() -> Win {
    open(MemoryHost::new(doc(), Policy::standalone()), None, (980.0, 900.0))
}

#[test]
fn selected_words_have_a_bar_that_takes_neither_them_nor_the_keyboard() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    assert!(w.has("selection-comment") && w.has("selection-copy") && !w.has("ask-pop"));
    assert_eq!(w.focused(), None, "the bar took the keyboard");
    for _ in 0..2 {
        assert_eq!(
            w.copied().as_deref(),
            Some("blue kettle"),
            "the copy took the selection"
        );
    }
    w.click("selection-copy");
    assert_eq!(w.rt.take_copy_request().unwrap().content().text(), "blue kettle");
    assert_eq!(w.rt.selected_text().as_deref(), Some("blue kettle"));
    assert!(w.host.applied().is_empty(), "something was asked");
}

#[test]
fn a_drag_over_one_block_leaves_its_words_to_copy() {
    let mut w = window();
    w.drag_over("md-one", "md-one");
    assert_eq!(w.copied().as_deref(), Some(FIRST));
    assert!(w.host.document().threads.is_empty());
}

#[test]
fn words_of_several_blocks_are_copied_whole_and_commented_whole() {
    let mut w = window();
    w.drag_over("md-one", "md-two");
    let both = format!("{FIRST}\n\n{SECOND}");
    assert_eq!(w.copied(), Some(both.clone()));
    w.comment();
    w.type_text("One tray?");
    w.cmd(Key::Enter);
    let doc = w.host.document();
    let t = &doc.threads[0];
    assert_eq!((t.block(), t.anchor.quote.as_str()), ("one", FIRST));
    let selected = t.messages[0].selected.as_ref().unwrap();
    assert_eq!(
        (selected.text.as_str(), &selected.blocks[..]),
        (both.as_str(), &["one".into(), "two".into()][..])
    );
    assert_eq!(t.messages[0].text, "One tray?");
    w.settle();
    assert!(
        w.words("quoted-t0001.1").contains(SECOND),
        "the thread does not show the words"
    );
}

/// CM's Draft keeps no selected words: they stand before the text, so its agent reads them.
#[test]
fn a_host_that_keeps_no_selected_words_gets_them_as_a_quote_in_the_text() {
    let host = MemoryHost::new(doc(), Policy::cm()).with_narrow_quotes();
    let mut w = open(host, None, (980.0, 900.0));
    w.drag_over("md-one", "md-two");
    w.comment();
    w.type_text("One tray?");
    w.cmd(Key::Enter);
    let m = &w.host.document().threads[0].messages[0];
    assert_eq!(m.selected, None);
    assert_eq!(
        m.text,
        format!("> {FIRST}\n>\n> {SECOND}\n>\n> — one, two\n\nOne tray?")
    );
}

#[test]
fn the_first_typed_letter_opens_the_comment() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.type_text("W");
    assert_eq!(w.focused().as_deref(), Some("ask-field"));
    w.type_text("hy?");
    assert_eq!(w.rt.state.composer.as_ref().unwrap().edit.text, "Why?");
    w.cmd(Key::Enter);
    assert_eq!(w.host.document().threads[0].messages[0].text, "Why?");
}

#[test]
fn an_untouched_question_closes_with_a_new_selection() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.comment();
    assert!(w.has("ask-pop"));
    w.drag_over("md-one", "md-three");
    assert!(!w.has("ask-pop"), "a question on other words stayed open");
}

#[test]
fn a_comment_takes_the_keyboard_and_is_sent_only_on_send() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.comment();
    assert!(w.has("ask-pop"), "the click closed the question");
    w.type_text("Why blue?");
    assert_eq!(w.rt.state.composer.as_ref().unwrap().edit.text, "Why blue?");
    assert!(w.host.applied().is_empty(), "typing asked");
    w.cmd(Key::Enter);
    let doc = w.host.document();
    assert_eq!(doc.threads.len(), 1);
    assert_eq!(doc.threads[0].anchor.quote, "blue kettle");
}

#[test]
fn words_inside_the_question_field_are_copied_from_the_field() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.comment();
    w.type_text("Why  синий?\n🫖");
    w.cmd(Key::Command('a'));
    assert_eq!(w.copied().as_deref(), Some("Why  синий?\n🫖"));
    assert!(w.host.applied().is_empty());
}

#[test]
fn a_typed_question_stays_while_other_words_are_copied() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.comment();
    w.type_text("Like the leaves?");
    w.drag_over("md-two", "md-two");
    assert_eq!(w.copied().as_deref(), Some(SECOND));
    let c = w.rt.state.composer.as_ref().expect("the typed question closed");
    assert_eq!((c.block.as_str(), c.edit.text.as_str()), ("one", "Like the leaves?"));
}

#[test]
fn typed_words_stay_and_the_new_words_can_be_copied_but_not_commented_over_them() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.type_text("L");
    w.select("md-two/b0", 0..5);
    assert!(w.has("selection-copy") && !w.has("selection-comment"));
    assert!(w.has("ask-pop"));
    // A host that keeps what is typed closes the first question and opens the second.
    let host = MemoryHost::new(doc(), Policy::standalone()).with_unfinished();
    let mut w = open(host, None, (980.0, 900.0));
    w.select("md-one/b0", 4..15);
    w.type_text("Like the leaves?");
    w.select("md-two/b0", 0..5);
    w.comment();
    let c = w.rt.state.composer.as_ref().unwrap();
    assert_eq!((c.block.as_str(), c.edit.text.as_str()), ("two", ""));
    assert!(
        w.words("block-one").contains("Like the leaves?"),
        "the first words are gone"
    );
}

#[test]
fn escape_and_a_click_elsewhere_take_the_bar_away() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("selection-bar") && w.rt.selected_text().is_none());
    w.select("md-one/b0", 4..8);
    assert!(w.has("selection-bar"));
    w.click("footer");
    assert!(!w.has("selection-bar"), "a click elsewhere left it open");
}

#[test]
fn tab_goes_from_the_selection_to_its_question() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.key(Key::Tab, Mods::default());
    w.type_text("Why?");
    assert_eq!(w.rt.state.composer.as_ref().unwrap().edit.text, "Why?");
}
