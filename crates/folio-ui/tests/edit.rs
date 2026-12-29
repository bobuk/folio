//! The person's own words in place (CM's Draft: a double click edits a text block, «Свой
//! вариант…» writes an own answer): the op carries the version the field opened on, and a
//! block that changed meanwhile keeps the typed words.

mod common;

use common::*;
use folio_core::{Content, Kind, Op};
use folio_ui::{Host, sample};
use rune::{Key, Mods, TextEdit};

/// Puts `t` in the open field, as typed.
fn fill(w: &mut Win, t: &str) {
    w.rt.update(|s, _| s.editor.as_mut().expect("no field open").edit = TextEdit::new(t));
    w.settle();
}

fn version(w: &Win, block: &str) -> folio_core::ContentVersion {
    w.host.document().block(block).unwrap().content_version()
}

#[test]
fn a_double_click_edits_a_text_block_on_its_version() {
    let mut w = window();
    let base = version(&w, "goal");
    w.double_press("md-goal");
    assert!(w.has("edit-field"), "a double click did not open the editor");
    assert!(w.rt.state.composer.is_none(), "the word it selected opened a question");
    assert_eq!(w.rt.state.editor.as_ref().unwrap().edit.text, sample::INTRO);
    fill(&mut w, "Новый текст цели.");
    w.press("edit-save");
    let want = Op::person(Kind::Edit {
        block: "goal".into(),
        base: Some(base),
        text: "Новый текст цели.".into(),
    });
    assert_eq!(w.last_op(), Some(want));
    assert!(!w.has("edit-field"), "the editor stayed open");
    assert_eq!(w.host.document().block("goal").unwrap().text(), "Новый текст цели.");
}

#[test]
fn cancel_closes_the_editor_and_sends_nothing() {
    let mut w = window();
    w.double_press("md-goal");
    fill(&mut w, "не то");
    assert!(w.rt.state.unsent(), "typed words do not hold the window");
    w.press("edit-cancel");
    assert!(!w.has("edit-field"));
    assert!(w.host.applied().is_empty());
}

#[test]
fn escape_closes_an_untouched_editor_and_keeps_typed_words_no_host_holds() {
    let mut w = window();
    w.double_press("md-goal");
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("edit-field"), "Esc left an untouched editor open");
    w.double_press("md-goal");
    fill(&mut w, "не то");
    w.key(Key::Escape, Mods::default());
    assert_eq!(
        w.rt.state.editor.as_ref().expect("Esc lost typed words").edit.text,
        "не то"
    );
    assert!(w.host.applied().is_empty());
}

#[test]
fn a_block_changed_meanwhile_keeps_the_typed_words_and_a_second_save_writes_over() {
    let mut w = window();
    w.double_press("md-goal");
    fill(&mut w, "Мой текст.");
    // The agent rewrites the block while the person types.
    let base = version(&w, "goal");
    w.host
        .apply(Op::agent(Kind::Revise {
            block: "goal".into(),
            base,
            content: Content::Text {
                text: "Текст агента.".into(),
            },
            depends_on: None,
            heading: None,
        }))
        .unwrap();
    w.settle();
    w.press("edit-save");
    assert!(
        !matches!(w.last_op().map(|o| o.kind), Some(Kind::Edit { .. })),
        "an edit on an old version went through"
    );
    let e = w.rt.state.editor.as_ref().expect("the editor closed on a conflict");
    assert_eq!(e.edit.text, "Мой текст.");
    assert!(w.has("edit-now") && w.has("edit-error"), "the conflict does not show");
    // The agent's words can be copied into the field, and commented.
    w.drag_words("edit-now", "Текст агента", 0);
    assert_eq!(w.rt.selected_text().as_deref(), Some("Текст агента"));
    assert!(w.has("selection-copy") && w.has("selection-comment"));
    let agents = version(&w, "goal");
    w.press("edit-save");
    let want = Op::person(Kind::Edit {
        block: "goal".into(),
        base: Some(agents),
        text: "Мой текст.".into(),
    });
    assert_eq!(w.last_op(), Some(want));
    assert!(!w.has("edit-error"));
}

#[test]
fn an_own_answer_is_sent_as_own_and_shows_as_chosen() {
    let mut w = window();
    let base = version(&w, "r1");
    assert!(!w.has("own-chosen-r1"));
    w.press("own-r1");
    assert!(w.has("own-field"), "«Свой вариант…» did not open its field");
    fill(&mut w, "Хранить в SQLite.");
    w.press("own-save");
    let want = Op::person(Kind::Own {
        block: "r1".into(),
        text: "Хранить в SQLite.".into(),
        base: Some(base),
    });
    assert_eq!(w.last_op(), Some(want));
    let doc = w.host.document();
    let Content::Decision(d) = &doc.block("r1").unwrap().content else {
        panic!("not a decision")
    };
    assert_eq!(d.own.as_deref(), Some("Хранить в SQLite."));
    assert!(
        w.has("own-chosen-r1") && w.has("who-r1"),
        "the own answer does not show as chosen"
    );
    assert!(!w.has("waits-r1"));
    // A press on it opens the field with the answer to change it.
    w.press("own-r1");
    assert_eq!(w.rt.state.editor.as_ref().unwrap().edit.text, "Хранить в SQLite.");
}
