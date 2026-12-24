//! What the outcome lists: every instruction once, in all its states, of any thread.

use folio_core::result::InstructionOutcome;

use super::common::{pick, written as doc};
use super::*;

/// One thread with four instructions, one in each state.
fn four_states() -> Document {
    let more = |w: &str| reply(1, w, MessageKind::Instruction);
    after([
        ask("Drop the second table.", MessageKind::Instruction),
        more("Name the first one."),
        more("Move it to another host."),
        more("Add a third."),
        completed(msg(1, 2), 1, "It is `drafts` in p1."),
        not_performed(msg(1, 3), 1, "There is one host."),
        withdraw(msg(1, 4)),
    ])
}

fn row(i: &InstructionOutcome) -> (String, &str, InstructionState, bool, Option<&str>) {
    let report = i.report.as_ref().map(|r| r.text.as_str());
    (i.message.to_string(), i.text.as_str(), i.state, i.remaining, report)
}

#[test]
fn the_outcome_lists_each_instruction_with_its_state_from_open_and_closed_threads() {
    use InstructionState::*;
    let want = [
        ("t0001.1".to_string(), "Drop the second table.", Open, true, None),
        (
            "t0001.2".to_string(),
            "Name the first one.",
            Completed,
            false,
            Some("It is `drafts` in p1."),
        ),
        (
            "t0001.3".to_string(),
            "Move it to another host.",
            NotPerformed,
            false,
            Some("There is one host."),
        ),
        ("t0001.4".to_string(), "Add a third.", Withdrawn, false, None),
    ];
    let open = four_states();
    let closed = then(&open, [close(1)]);
    for d in [&open, &closed] {
        let out = d.outcome();
        assert_eq!(out.instructions.iter().map(row).collect::<Vec<_>>(), want);
        assert!(out.instructions.iter().all(|i| i.block == "goal" && i.thread == t(1)));
        assert!(out.inherited.is_empty());
        assert_eq!(out.remaining(), 1);
    }
}

#[test]
fn an_instruction_with_a_history_is_one_entry() {
    let d = then(
        &instructed(),
        [completed(msg(1, 1), 1, "Dropped it."), withdraw(msg(1, 1))],
    );
    let out = d.outcome();
    let i = &out.instructions[0];
    assert_eq!(
        (i.state, i.activation, i.remaining),
        (InstructionState::Withdrawn, 1, false)
    );
    assert_eq!(
        i.report.as_ref().unwrap().text,
        "Dropped it.",
        "what was done stays known"
    );
    let d = then(&d, [instruct(msg(1, 1))]);
    let out = d.outcome();
    assert_eq!(out.instructions.len(), 1);
    insta::assert_json_snapshot!(out.instructions[0], @r#"
    {
      "message": "t0001.1",
      "thread": "t0001",
      "block": "goal",
      "quote": "",
      "text": "Drop the second table.",
      "state": "open",
      "remaining": true,
      "activation": 2,
      "history": [
        {
          "activation": 1,
          "state": "withdrawn",
          "report": {
            "outcome": "completed",
            "text": "Dropped it."
          }
        }
      ]
    }
    "#);
}

#[test]
fn open_instructions_do_not_hold_done_and_the_old_conditions_do() {
    let d = then(&four_states(), [done()]);
    assert!(d.done());
    assert_eq!(d.outcome().remaining(), 1);
    let waits = then(
        &doc(Some(WaitReason::Scope), &POLICY),
        [ask("Drop it.", MessageKind::Instruction)],
    );
    assert_eq!(refused(&waits, done()).rule(), "not_ready");
    let rewrite = then(&four_states(), [pick("store", 1)]);
    assert_eq!(refused(&rewrite, done()).rule(), "not_ready");
}

#[test]
fn the_outcome_stands_after_done_until_the_document_is_reopened() {
    let d = then(&four_states(), [done()]);
    let out = d.outcome();
    for op in [
        completed(msg(1, 1), 1, "Dropped it."),
        withdraw(msg(1, 1)),
        instruct(msg(1, 4)),
        reply(1, "One more.", MessageKind::Instruction),
    ] {
        assert_eq!(refused(&d, op).rule(), "done");
    }
    assert_eq!(d.outcome(), out);
    let d = then(&d, [Op::person(Kind::Reopen), completed(msg(1, 1), 1, "Dropped it.")]);
    assert_eq!(d.outcome().remaining(), 0);
}

#[test]
fn an_outcome_stored_before_the_instructions_reads() {
    let mut old = serde_json::to_value(written(None, &POLICY).outcome()).unwrap();
    let fields = old.as_object_mut().unwrap();
    assert!(fields.remove("instructions").is_some() && fields.remove("inherited").is_some());
    let out: Outcome = serde_json::from_value(old).unwrap();
    assert!(out.instructions.is_empty() && out.inherited.is_empty());
}
