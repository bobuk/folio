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
fn words_of_one_block_are_copied_while_their_question_is_open() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    let c = w.rt.state.composer.as_ref().expect("no question opened");
    assert_eq!(c.anchor.quote, "blue kettle");
    assert!(w.has("ask-pop"));
    assert_eq!(w.focused(), None, "the question took the keyboard");
    assert_eq!(w.copied().as_deref(), Some("blue kettle"));
    assert_eq!(
        w.copied().as_deref(),
        Some("blue kettle"),
        "the copy took the selection"
    );
    assert!(w.host.applied().is_empty(), "something was asked");
}

#[test]
fn a_drag_over_one_block_leaves_its_words_to_copy() {
    let mut w = window();
    w.drag_over("md-one", "md-one");
    assert!(w.has("ask-pop"));
    assert_eq!(w.copied().as_deref(), Some(FIRST));
    assert!(w.host.document().threads.is_empty());
}

#[test]
fn words_of_several_blocks_are_copied_whole_and_open_no_question() {
    let mut w = window();
    w.drag_over("md-one", "md-two");
    assert!(w.rt.state.composer.is_none(), "a question on the first block opened");
    assert_eq!(w.copied(), Some(format!("{FIRST}\n\n{SECOND}")));
    assert!(w.host.applied().is_empty() && w.host.document().threads.is_empty());
}

#[test]
fn a_selection_that_grows_over_a_second_block_closes_the_untouched_question() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    assert!(w.has("ask-pop"));
    w.drag_over("md-one", "md-three");
    assert!(!w.has("ask-pop"), "a question on other words stayed open");
}

#[test]
fn a_question_takes_the_keyboard_on_a_click_and_is_sent_only_on_send() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.click("ask-field");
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
    w.click("ask-field");
    w.type_text("Why  синий?\n🫖");
    w.cmd(Key::Command('a'));
    assert_eq!(w.copied().as_deref(), Some("Why  синий?\n🫖"));
    assert!(w.host.applied().is_empty());
}

#[test]
fn a_typed_question_stays_while_other_words_are_copied() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.click("ask-field");
    w.type_text("Like the leaves?");
    w.drag_over("md-two", "md-two");
    assert_eq!(w.copied().as_deref(), Some(SECOND));
    let c = w.rt.state.composer.as_ref().expect("the typed question closed");
    assert_eq!((c.block.as_str(), c.edit.text.as_str()), ("one", "Like the leaves?"));
}

#[test]
fn an_untouched_question_closes_on_escape_and_on_a_click_elsewhere() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("ask-pop"), "Esc left it open");
    w.select("md-one/b0", 4..8);
    assert!(w.has("ask-pop"));
    w.click("footer");
    assert!(!w.has("ask-pop"), "a click elsewhere left it open");
}

#[test]
fn tab_goes_from_the_selection_to_its_question() {
    let mut w = window();
    w.select("md-one/b0", 4..15);
    w.key(Key::Tab, Mods::default());
    w.type_text("Why?");
    assert_eq!(w.rt.state.composer.as_ref().unwrap().edit.text, "Why?");
}
