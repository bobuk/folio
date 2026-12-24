//! Who may say the kind, take back and report, and on which activation.

use rstest::rstest;

use super::common::version;
use super::*;

#[test]
fn a_new_message_is_an_explicit_question_unless_the_person_says_instruction() {
    let d = after([
        ask("Which drafts?", MessageKind::default()),
        reply(1, "Drop the table.", MessageKind::Instruction),
    ]);
    let kinds: Vec<_> = d.threads[0].messages.iter().map(|m| (m.kind, m.activation())).collect();
    assert_eq!(
        kinds,
        [
            (Some(MessageKind::Question), None),
            (Some(MessageKind::Instruction), Some(1))
        ]
    );
    assert_eq!(state(&d, &msg(1, 2)), Some(InstructionState::Open));
    // An op stored before the kinds is a question too.
    let old = r#"{"by":"person","op":"reply","thread":"t0001","text":"And then?"}"#;
    let d = then(&d, [serde_json::from_str::<Op>(old).unwrap()]);
    assert_eq!(d.threads[0].messages[2].kind, Some(MessageKind::Question));
}

#[test]
fn only_a_report_completes_an_instruction() {
    let d = instructed();
    let suggest = Op::agent(Kind::Suggest {
        thread: t(1),
        id: None,
        to: Some(msg(1, 1)),
        base: version(&d, "goal"),
        text: "Keep every Draft.".into(),
    });
    let d = then(&d, [answer(msg(1, 1), "I will do it."), suggest]);
    let s = d.threads[0].suggestions[0].clone();
    let accept = Op::person(Kind::Accept {
        suggestion: s.id,
        base: s.base,
    });
    let d = then(&d, [accept, close(1)]);
    assert_eq!(state(&d, &msg(1, 1)), Some(InstructionState::Open));
    let d = then(&d, [completed(msg(1, 1), 1, "Dropped it from p1.")]);
    assert_eq!(state(&d, &msg(1, 1)), Some(InstructionState::Completed));
}

#[test]
fn a_report_in_a_closed_thread_does_not_reopen_it() {
    let d = then(&instructed(), [close(1)]);
    let d = then(&d, [not_performed(msg(1, 1), 1, "The table is not ours.")]);
    assert!(d.threads[0].closed());
    let m = &d.threads[0].messages[0];
    assert_eq!(m.instruction_state(), Some(InstructionState::NotPerformed));
    assert_eq!((m.id.clone(), m.text.as_str()), (msg(1, 1), "Drop the second table."));
    assert_eq!(d.threads[0].messages.len(), 1, "a report is no message of the thread");
}

#[test]
fn the_same_report_again_changes_nothing_and_another_one_is_refused() {
    let d = then(&instructed(), [completed(msg(1, 1), 1, "Dropped it.")]);
    let again = apply(&d, completed(msg(1, 1), 1, " Dropped it.\n"), &POLICY).unwrap();
    assert!(again.noop);
    assert_eq!(again.document, d);
    for other in [
        completed(msg(1, 1), 1, "Something else."),
        not_performed(msg(1, 1), 1, "Dropped it."),
    ] {
        assert_eq!(refused(&d, other).rule(), "report.decided");
    }
}

#[rstest]
#[case::blank(completed(msg(1, 1), 1, " \n"), "report.text", ExitCode::Usage)]
#[case::a_blank_reason(not_performed(msg(1, 1), 1, ""), "report.text", ExitCode::Usage)]
#[case::no_message(completed(msg(1, 9), 1, "x"), "no_message", ExitCode::NotFound)]
#[case::no_thread(completed(msg(7, 1), 1, "x"), "no_thread", ExitCode::NotFound)]
#[case::a_question(completed(msg(1, 2), 1, "x"), "report.kind", ExitCode::Refused)]
#[case::an_answer(completed(msg(1, 3), 1, "x"), "report.kind", ExitCode::Refused)]
#[case::a_later_activation(completed(msg(1, 1), 2, "x"), "stale", ExitCode::PreconditionFailed)]
#[case::no_activation(completed(msg(1, 1), 0, "x"), "stale", ExitCode::PreconditionFailed)]
fn a_report_needs_words_and_the_current_activation(#[case] op: Op, #[case] rule: &str, #[case] code: ExitCode) {
    let d = then(
        &instructed(),
        [
            reply(1, "Why two?", MessageKind::Question),
            answer(msg(1, 2), "By mistake."),
        ],
    );
    let e = refused(&d, op);
    assert_eq!((e.rule(), e.exit_code()), (rule, code), "{e}");
}

#[test]
fn a_question_made_an_instruction_is_open_work() {
    let d = after([ask("Drop it?", MessageKind::Question)]);
    let d = then(&d, [answer(msg(1, 1), "Yes."), close(1), instruct(msg(1, 1))]);
    assert_eq!(state(&d, &msg(1, 1)), Some(InstructionState::Open));
    assert!(d.threads[0].closed(), "the kind changes in a closed thread");
    let again = apply(&d, instruct(msg(1, 1)), &POLICY).unwrap();
    assert!(again.noop, "the kind it has already");
}

#[test]
fn an_instruction_made_a_question_is_withdrawn_and_takes_no_late_report() {
    let d = then(&instructed(), [withdraw(msg(1, 1))]);
    let m = &d.threads[0].messages[0];
    assert_eq!(m.kind, Some(MessageKind::Question));
    assert_eq!(m.instruction_state(), Some(InstructionState::Withdrawn));
    let e = refused(&d, completed(msg(1, 1), 1, "Dropped it."));
    assert_eq!((e.rule(), e.exit_code()), ("stale", ExitCode::PreconditionFailed));
    assert!(e.to_string().contains("activation 1 (withdrawn)"), "{e}");
}

#[test]
fn a_new_activation_is_not_completed_by_an_earlier_report() {
    let d = then(
        &instructed(),
        [
            completed(msg(1, 1), 1, "Dropped it."),
            withdraw(msg(1, 1)),
            instruct(msg(1, 1)),
        ],
    );
    let m = &d.threads[0].messages[0];
    assert_eq!(
        (m.activation(), m.instruction_state()),
        (Some(2), Some(InstructionState::Open))
    );
    assert_eq!(m.activations[0].report.as_ref().unwrap().text, "Dropped it.");
    assert!(m.activations[0].withdrawn);
    // The very call that was good for the first one.
    let e = refused(&d, completed(msg(1, 1), 1, "Dropped it."));
    assert_eq!(e.exit_code(), ExitCode::PreconditionFailed);
    let d = then(&d, [completed(msg(1, 1), 2, "Dropped the new one too.")]);
    let states: Vec<_> = d.threads[0].messages[0]
        .activations
        .iter()
        .map(Activation::state)
        .collect();
    assert_eq!(states, [InstructionState::Withdrawn, InstructionState::Completed]);
}

#[rstest]
#[case::the_agent_takes_back(Author::Agent, withdraw(msg(1, 1)))]
#[case::the_agent_instructs(Author::Agent, instruct(msg(1, 2)))]
#[case::the_daemon_takes_back(Author::Daemon, withdraw(msg(1, 1)))]
#[case::the_person_reports(Author::Person, completed(msg(1, 1), 1, "x"))]
#[case::the_daemon_reports(Author::Daemon, completed(msg(1, 1), 1, "x"))]
#[case::the_agent_writes_one(Author::Agent, ask("x", MessageKind::Instruction))]
fn the_kind_is_the_persons_and_the_report_the_agents(#[case] by: Author, #[case] op: Op) {
    let d = then(&instructed(), [reply(1, "Why two?", MessageKind::Question)]);
    let e = refused(&d, Op { by, ..op });
    assert_eq!((e.rule(), e.exit_code()), ("rights", ExitCode::Refused));
}

#[test]
fn an_answer_of_the_agent_has_no_kind_to_change() {
    let d = then(&instructed(), [answer(msg(1, 1), "Soon.")]);
    assert_eq!(refused(&d, instruct(msg(1, 2))).rule(), "kind.author");
    assert_eq!(refused(&d, instruct(msg(1, 5))).rule(), "no_message");
}

#[test]
fn an_instruction_is_no_question_that_waits_for_an_answer() {
    let d = instructed();
    assert_eq!(d.threads[0].unanswered().count(), 0);
    assert_eq!(d.open_threads().count(), 0);
    let d = then(
        &after([ask("Why two?", MessageKind::Question)]),
        [reply(1, "Drop one.", MessageKind::Instruction)],
    );
    let waits: Vec<_> = d.threads[0].unanswered().map(|m| m.id.clone()).collect();
    assert_eq!(waits, [msg(1, 1)], "the question before it still waits");
    assert_eq!(d.outcome().open_threads[0].question, "Why two?");
    // Taken back, it is a question like any other.
    let d = then(&instructed(), [withdraw(msg(1, 1))]);
    assert_eq!(d.threads[0].unanswered().count(), 1);
}
