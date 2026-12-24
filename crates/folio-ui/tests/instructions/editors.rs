//! The kind of a message being written.

use rstest::rstest;

use super::*;

#[derive(Clone, Copy, Debug)]
enum By {
    Press,
    Shortcut,
}

impl Win {
    fn change(&mut self, by: By, button: &str) {
        match by {
            By::Press => self.press(button),
            By::Shortcut => self.shortcut(),
        }
    }
}

#[rstest]
fn a_new_message_is_a_question_until_the_person_changes_it(#[values(By::Press, By::Shortcut)] by: By) {
    let mut w = with(plan());
    w.ask_on("goal");
    w.type_text("Add tra");
    assert!(w.says("ask-kind").starts_with("Вопрос"));
    w.change(by, "ask-kind");
    assert!(w.says("ask-kind").starts_with("Инструкция"));
    assert_eq!(w.focused().as_deref(), Some("ask-field"), "the field lost the focus");
    w.type_text("ins.");
    w.cmd(Key::Enter);
    assert_eq!(w.last_op(), Some(ask("goal", "Add trains.", MessageKind::Instruction)));
    assert_eq!(w.state(&mid(1, 1)), Some(InstructionState::Open));

    w.ask_on("steps");
    assert!(
        w.says("ask-kind").starts_with("Вопрос"),
        "the next message is a question again"
    );
    w.change(by, "ask-kind");
    w.change(by, "ask-kind");
    w.type_text("Why?");
    w.press("ask-send");
    assert_eq!(w.last_op(), Some(ask("steps", "Why?", MessageKind::Question)));
}

#[rstest]
fn a_reply_has_a_kind_of_its_own(#[values(By::Press, By::Shortcut)] by: By) {
    let two = [
        ask("goal", "One?", MessageKind::Question),
        ask("steps", "Two?", MessageKind::Question),
    ];
    let mut w = with(after(&plan(), two));
    w.press("reply-t0002");
    w.type_text("Name it");
    w.change(by, "reply-kind-t0002");
    assert_eq!(w.focused().as_deref(), Some("reply-t0002"));
    w.type_text(" notes.");
    assert!(w.says("reply-kind-t0002").starts_with("Инструкция"));
    assert!(
        w.says("reply-kind-t0001").starts_with("Вопрос"),
        "the other thread changed"
    );
    w.cmd(Key::Enter);
    assert_eq!(w.last_op(), Some(instruct(2, "Name it notes.")));
    assert!(w.says("reply-kind-t0002").starts_with("Вопрос"), "the next reply");
    assert_eq!(w.host.applied().len(), 1, "a sent message changed too");
}

#[test]
fn the_shortcut_changes_only_the_field_with_the_focus() {
    let mut w = with(after(&plan(), [ask("steps", "Two?", MessageKind::Question)]));
    w.ask_on("goal");
    w.type_text("a new message");
    w.press("reply-t0001");
    w.shortcut();
    assert!(w.says("reply-kind-t0001").starts_with("Инструкция"));
    assert!(w.says("ask-kind").starts_with("Вопрос"));
    assert_eq!(w.rt.state.composer.as_ref().unwrap().edit.text, "a new message");
}

#[test]
fn the_shortcut_does_nothing_where_no_message_is_written_or_selected() {
    let mut w = with(after(&plan(), [ask("steps", "Two?", MessageKind::Question)]));
    let kinds = ["reply-kind-t0001", "state-t0001.1"];
    let before = kinds.map(|k| w.says(k));
    w.rt.update(|_, tx| tx.blur());
    w.settle();
    w.shortcut();
    w.rt.update(|s, tx| assert!(s.open_editor("goal", folio_ui::Writes::Text, tx)));
    w.settle();
    w.settle();
    assert_eq!(w.focused().as_deref(), Some("edit-field"));
    w.type_text("X");
    let typed = w.rt.state.editor.as_ref().unwrap().edit.text.clone();
    w.shortcut();
    assert_eq!(w.rt.state.editor.as_ref().unwrap().edit.text, typed);
    assert_eq!(w.focused().as_deref(), Some("edit-field"));
    assert_eq!(kinds.map(|k| w.says(k)), before);
    assert!(w.host.applied().is_empty());
}

#[test]
fn a_refused_message_keeps_its_words_and_its_kind() {
    let mut w = with(plan());
    w.ask_on("goal");
    w.type_text("Add trains.");
    w.shortcut();
    w.host.apply(Op::person(Kind::Done { at: 5 })).unwrap();
    w.cmd(Key::Enter);
    let c = w.rt.state.composer.as_ref().expect("the words are gone");
    assert_eq!(
        (c.edit.text.as_str(), c.kind),
        ("Add trains.", MessageKind::Instruction)
    );
}
