//! The list of keys, the keyboard alone, and the typed words over a reload.

use folio_core::{Kind, Policy};
use folio_ui::{MemoryHost, sample};
use rune::{Key, Mods};

use crate::common::*;

#[test]
fn the_help_lists_the_keys_the_documents_name() {
    let host = MemoryHost::new(sample::document(), Policy::standalone());
    let mut w = open(host.with_navigation().with_instructions(), None, WIDE);
    w.press("nav-help");
    let help = w.words("help-keys");
    let docs = [
        include_str!("../../../../docs/commands.md"),
        include_str!("../../../../SPEC.md"),
    ];
    for keys in ["⇧⌘O", "⌘F", "⇧⌘J", "⌘/", "⌘Enter", "⌘⇧I", "⌘D", "⌘W", "Esc", "⇧Enter"] {
        assert!(help.contains(keys), "{keys} is not in the help: {help}");
        for d in docs {
            assert!(d.contains(keys), "{keys} is not in a document");
        }
    }
    // Tab stays in the help; the keys work over it; Escape closes the top panel only.
    w.key(Key::Tab, Mods::default());
    assert_eq!(w.focus().as_deref(), Some("help-close"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("help"));
    w.cmd(Key::Command('f'));
    w.cmd(Key::Command('/'));
    assert!(w.has("help") && w.has("search"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("help") && w.has("search"));
    assert_eq!(w.focus().as_deref(), Some("search-field"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("search"));
}

#[test]
fn the_buttons_of_the_bar_are_reached_by_tab_and_pressed_by_enter() {
    let mut w = navigated(sample::document(), Policy::standalone(), NARROW);
    for key in ["nav-outline", "nav-search", "nav-help"] {
        w.key(Key::Tab, Mods::default());
        assert_eq!(w.focus().as_deref(), Some(key));
    }
    w.key(Key::Enter, Mods::default());
    assert!(w.has("help"));
    w.key(Key::Enter, Mods::default());
    assert_eq!(w.focus().as_deref(), Some("nav-help"));
    w.shift(Key::Tab);
    assert_eq!(w.focus().as_deref(), Some("nav-search"));
    // The buttons of the strip at the bottom come last.
    for key in ["nav-outline", "done", "nav-next", "remaining"] {
        w.shift(Key::Tab);
        assert_eq!(w.focus().as_deref(), Some(key));
    }
    w.key(Key::Enter, Mods::default());
    assert_eq!(w.focus().as_deref(), Some("hold-decision-r1"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("remaining-list"));
    assert_eq!(w.focus().as_deref(), Some("remaining"), "the focus did not come back");
}

#[test]
fn typed_words_stay_while_the_person_goes_round_and_the_document_changes() {
    let mut w = navigated(sample::document(), Policy::standalone(), WIDE);
    w.rt.update(|s, tx| {
        *s.field(Some(&tid(3))) = rune::TextEdit::new("Ответ пишу");
        assert!(s.open_editor("goal", folio_ui::Writes::Text, tx));
    });
    w.settle();
    w.type_text("Мой текст. ");
    let typed = w.rt.state.editor.as_ref().unwrap().edit.text.clone();
    assert!(typed.contains("Мой текст."));
    w.shift_cmd('j');
    w.shift_cmd('o');
    w.press("outline-block-store");
    w.cmd(Key::Command('d'));
    agent(
        &w,
        Kind::Answer {
            thread: tid(3),
            to: None,
            text: "Под цитатой.".into(),
        },
    );
    w.settle();
    assert!(
        w.words("thread-t0003").contains("Под цитатой."),
        "the new answer did not come"
    );
    assert_eq!(w.focus().as_deref(), Some("decision-r1"), "a reload moved the focus");
    let s = &w.rt.state;
    assert_eq!(s.editor.as_ref().unwrap().edit.text, typed);
    assert_eq!(s.replies[&tid(3)].text, "Ответ пишу");
}

#[test]
fn escape_closes_a_question_at_a_selection_before_the_search_under_it() {
    let mut w = navigated(sample::document(), Policy::standalone(), WIDE);
    w.cmd(Key::Command('f'));
    w.drag_over("md-goal", "md-goal");
    assert!(w.has("selection-bar") && w.has("search"));
    assert_eq!(w.focused(), None, "the selection took the keyboard");
    assert!(w.copied().is_some_and(|t| !t.is_empty()));
    w.comment();
    assert!(w.has("ask-pop") && w.has("search"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("ask-pop") && w.has("search"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("search"));
}
