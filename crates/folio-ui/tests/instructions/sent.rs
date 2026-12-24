//! The kind, the state and the reports of a sent message, also in a closed thread.

use rstest::rstest;

use super::*;

fn unfolded() -> Win {
    let mut w = with(four_states());
    assert!(!w.has("sent-t0001.3"), "a closed thread is folded");
    w.press("thread-t0001");
    w
}

#[test]
fn a_closed_thread_shows_every_state_and_report_when_unfolded() {
    let w = unfolded();
    for (id, words) in [
        ("t0001.1", "Вопрос"),
        ("t0001.4", "Инструкция · выполнена"),
        ("t0001.5", "Инструкция · не выполнена"),
        ("t0001.6", "Вопрос · инструкция отозвана"),
    ] {
        assert_eq!(w.says(&format!("state-{id}")), words, "{id}");
    }
    assert!(w.says("state-t0001.3").starts_with("Инструкция · открыта · "));
    assert_eq!(w.says("report-t0001.4-1"), "Выполнено: Added planes.");
    assert_eq!(w.says("report-t0001.5-1"), "Не выполнено: There is one place.");
    assert!(!w.has("kind-t0001.2"), "the agent's answer has a kind");
}

#[rstest]
#[case::ru(Lang::Ru, ["Инструкция · выполнена", "Инструкция · не выполнена", "Вопрос · инструкция отозвана"], "открыта", "Выполнено")]
#[case::en(Lang::En, ["Instruction · completed", "Instruction · not performed", "Question · instruction withdrawn"], "open", "Completed")]
#[case::uk(Lang::Uk, ["Інструкція · виконана", "Інструкція · не виконана", "Питання · інструкцію відкликано"], "відкрита", "Виконано")]
fn the_words_are_in_the_persons_language(
    #[case] lang: Lang,
    #[case] states: [&str; 3],
    #[case] open: &str,
    #[case] report: &str,
) {
    let mut w = unfolded();
    w.speak(lang);
    let said = ["state-t0001.4", "state-t0001.5", "state-t0001.6"].map(|k| w.says(k));
    assert_eq!(said, states);
    assert!(w.says("state-t0001.3").contains(&format!(" · {open} · ")));
    assert_eq!(w.says("report-t0001.4-1"), format!("{report}: Added planes."));
}

#[test]
fn a_press_changes_the_kind_in_a_closed_thread() {
    let mut w = unfolded();
    w.press("kind-t0001.3");
    assert_eq!(w.last_op(), Some(set_kind(mid(1, 3), MessageKind::Question)));
    assert_eq!(w.state(&mid(1, 3)), Some(InstructionState::Withdrawn));
    w.press("kind-t0001.3");
    assert_eq!(w.state(&mid(1, 3)), Some(InstructionState::Open));
    assert!(w.has("report-t0001.3-1"), "the first activation is gone");
    assert_eq!(w.says("report-t0001.3-1"), "Раньше (1) · инструкция отозвана");
    let d = w.host.document();
    assert!(d.thread(&tid(1)).unwrap().closed(), "the thread opened");
}

#[test]
fn a_report_made_before_a_withdrawal_stays_beside_the_new_activation() {
    let mut w = unfolded();
    w.press("kind-t0001.4");
    w.press("kind-t0001.4");
    assert_eq!(w.says("report-t0001.4-1"), "Раньше (1) · Выполнено: Added planes.");
    assert!(w.says("state-t0001.4").starts_with("Инструкция · открыта"));
}

#[test]
fn the_shortcut_changes_the_selected_message_alone() {
    let mut w = unfolded();
    w.press("msg-t0001.1");
    assert_eq!(
        w.focused().as_deref(),
        Some("sent-t0001.1"),
        "a press did not select it"
    );
    w.shortcut();
    assert_eq!(w.host.applied(), [set_kind(mid(1, 1), MessageKind::Instruction)]);
    assert_eq!(w.focused().as_deref(), Some("sent-t0001.1"));
    w.rt.update(|_, tx| tx.focus("sent-t0001.4", true));
    w.settle();
    w.shortcut();
    assert_eq!(w.host.applied().len(), 2);
    assert_eq!(w.last_op(), Some(set_kind(mid(1, 4), MessageKind::Question)));
}

#[test]
fn a_press_on_the_kind_of_a_sent_message_leaves_what_is_being_typed() {
    let mut w = unfolded();
    w.ask_on("steps");
    w.type_text("half a tho");
    w.press("kind-t0001.3");
    assert_eq!(w.focused().as_deref(), Some("ask-field"));
    w.type_text("ught");
    let c = w.rt.state.composer.as_ref().unwrap();
    assert_eq!(
        (c.edit.text.as_str(), c.kind),
        ("half a thought", MessageKind::Question)
    );
}

#[test]
fn an_old_message_says_that_it_has_no_kind_and_can_get_one() {
    let mut doc = after(&plan(), [ask("goal", "Add trains.", MessageKind::Question)]);
    doc.threads[0].messages[0].kind = None;
    let mut w = with(doc);
    assert_eq!(w.says("state-t0001.1"), "Вид не указан · осталось без ответа");
    assert_eq!(w.says("inherited-left"), "Старых сообщений без ответа: 1");
    w.press("kind-t0001.1");
    assert_eq!(w.kinds(1), [Some(MessageKind::Instruction)]);
    assert!(!w.has("inherited-left"));
}

#[test]
fn an_open_instruction_says_what_the_agent_does_about_it() {
    let mut w = unfolded();
    w.host.agent_seen(clock());
    w.settle();
    assert_eq!(w.says("state-t0001.3"), "Инструкция · открыта · в очереди");
    w.host.working(mid(1, 3), "edits the goal", clock());
    w.settle();
    assert_eq!(
        w.says("state-t0001.3"),
        "Инструкция · открыта · Агент работает · edits the goal"
    );
}
