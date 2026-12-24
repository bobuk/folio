//! The kind of what was typed and not sent, where the host keeps it: an unsent instruction
//! never comes back as a question.

use folio_ui::{Place, Unfinished};
use rstest::rstest;

use super::*;

fn host() -> MemoryHost {
    let doc = after(&plan(), [ask("steps", "Why a table?", MessageKind::Question)]);
    let host = MemoryHost::new(doc, Policy::standalone());
    host.with_instructions().with_unfinished()
}

fn window(host: &MemoryHost) -> Win {
    open(host.clone(), None, SIZE)
}

fn kept(host: &MemoryHost) -> Vec<Unfinished> {
    host.unfinished().unwrap().unwrap()
}

#[rstest]
#[case::ru(Lang::Ru, "Неотправленная инструкция ко всему блоку: Add trains.")]
#[case::en(Lang::En, "Unsent instruction on the whole block: Add trains.")]
#[case::uk(Lang::Uk, "Ненадіслана інструкція до всього блоку: Add trains.")]
fn an_unsent_instruction_opens_again_and_is_sent_as_one(#[case] lang: Lang, #[case] row: &str) {
    let host = host();
    let mut w = window(&host);
    w.ask_on("goal");
    w.type_text("Add trains.");
    w.shortcut();
    assert_eq!(
        kept(&host)[0].kind,
        MessageKind::Instruction,
        "a new kind alone is kept"
    );
    w.key(Key::Escape, Mods::default());
    drop(w);
    let mut w = window(&host);
    w.speak(lang);
    assert!(w.says("kept-goal-0").starts_with(row), "{}", w.says("kept-goal-0"));
    w.press("kept-open-goal-0");
    assert_eq!(w.rt.state.composer.as_ref().unwrap().kind, MessageKind::Instruction);
    w.press("ask-send");
    assert_eq!(w.last_op(), Some(ask("goal", "Add trains.", MessageKind::Instruction)));
    assert_eq!(kept(&host), []);
}

#[test]
fn the_same_place_asked_again_has_the_kind_it_had() {
    let host = host();
    let mut w = window(&host);
    w.select("md-goal/b0", 0..5);
    w.click("ask-field");
    w.type_text("Say pages.");
    w.press("ask-kind");
    w.key(Key::Escape, Mods::default());
    w.select("md-goal/b0", 6..10);
    assert!(w.says("ask-kind").starts_with("Вопрос"), "other words took the kind");
    w.key(Key::Escape, Mods::default());
    w.select("md-goal/b0", 0..5);
    assert!(w.says("ask-kind").starts_with("Инструкция"));
}

#[test]
fn an_unsent_reply_keeps_its_kind_in_a_new_window_until_it_is_dropped() {
    let host = host();
    let mut w = window(&host);
    w.press("reply-t0001");
    w.type_text("Name it notes.");
    w.press("reply-kind-t0001");
    drop(w);
    let mut w = window(&host);
    assert!(w.says("reply-kind-t0001").starts_with("Инструкция"));
    w.press("drop-reply-t0001");
    assert!(
        w.says("reply-kind-t0001").starts_with("Вопрос"),
        "the next reply took the kind"
    );
    drop(w);
    let mut w = window(&host);
    assert!(w.says("reply-kind-t0001").starts_with("Вопрос"));
    w.press("reply-t0001");
    w.type_text("Why?");
    w.cmd(Key::Enter);
    assert_eq!(w.kinds(1), [Some(MessageKind::Question); 2]);
}

#[test]
fn the_kind_of_a_field_with_no_words_is_not_kept() {
    let host = host();
    let mut w = window(&host);
    w.ask_on("goal");
    w.shortcut();
    w.press("reply-kind-t0001");
    assert_eq!(kept(&host), []);
    w.type_text("Add trains.");
    let k = kept(&host);
    assert_eq!((k.len(), k[0].kind), (1, MessageKind::Instruction));
    assert!(matches!(k[0].place, Place::Ask(_)));
}

/// The question of a selection leaves the selection and the keyboard alone, and is still the one
/// being written.
#[rstest]
fn the_question_at_a_selection_changes_its_kind_before_a_click(#[values(true, false)] button: bool) {
    let mut w = with(plan());
    w.select("md-goal/b0", 0..5);
    assert_eq!(w.focused(), None);
    if button {
        w.click("ask-kind");
    } else {
        w.shortcut();
    }
    assert!(w.says("ask-kind").starts_with("Инструкция"));
    assert_eq!(w.copied().as_deref(), Some("Notes"), "the selection went");
    w.click("ask-field");
    w.type_text("Say pages.");
    w.cmd(Key::Enter);
    assert_eq!(w.state(&mid(1, 1)), Some(InstructionState::Open));
}
