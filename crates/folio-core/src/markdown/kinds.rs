//! The kind of a person's message and the work on an instruction, as attributes of its id
//! line (SPEC §3): `kind=question|instruction`, then for each activation, from 1,
//! `state.N=open|completed|not_performed|withdrawn` and `report.N="…"`. An activation the
//! person took back after a report has both: `state.1=completed,withdrawn`.
//!
//! A message with none of them is older than the kinds; folio never adds them on its own.

use super::Severity;
use super::attrs::AttrList;
use crate::model::{Activation, Author, Message, MessageKind, Report, ReportOutcome};

/// What is wrong with the attributes: how bad, the rule, the words.
pub type Fault = (Severity, &'static str, String);

fn outcome_key(o: ReportOutcome) -> &'static str {
    match o {
        ReportOutcome::Completed => "completed",
        ReportOutcome::NotPerformed => "not_performed",
    }
}

fn state_value(a: &Activation) -> String {
    match (&a.report, a.withdrawn) {
        (None, false) => "open".into(),
        (None, true) => "withdrawn".into(),
        (Some(r), false) => outcome_key(r.outcome).into(),
        (Some(r), true) => format!("{},withdrawn", outcome_key(r.outcome)),
    }
}

/// The number of a `state.N` or `report.N` key.
fn numbered(key: &str) -> Option<u32> {
    let n = key.strip_prefix("state.").or_else(|| key.strip_prefix("report."))?;
    n.parse().ok().filter(|k: &u32| *k > 0 && k.to_string() == n)
}

/// The kind and the activations of a message by `author`, and what does not read. Nothing
/// that reads is dropped because of the rest.
pub fn read(a: &AttrList, author: Author) -> (Option<MessageKind>, Vec<Activation>, Vec<Fault>) {
    let mut faults = Vec::new();
    if author != Author::Person {
        return (None, Vec::new(), faults);
    }
    let kind = match a.pair("kind") {
        None => None,
        Some("question") => Some(MessageKind::Question),
        Some("instruction") => Some(MessageKind::Instruction),
        Some(other) => {
            let words = format!("kind={other} is not question or instruction; the message counts as one with no kind");
            faults.push((Severity::Warning, "message.kind", words));
            None
        }
    };
    let mut fault = |rule, words: String| faults.push((Severity::Error, rule, words));
    let mut activations = Vec::new();
    for n in 1u32.. {
        let Some(state) = a.pair(&format!("state.{n}")) else {
            break;
        };
        let (outcome, withdrawn) = match state {
            "open" => (None, false),
            "withdrawn" => (None, true),
            "completed" => (Some(ReportOutcome::Completed), false),
            "not_performed" => (Some(ReportOutcome::NotPerformed), false),
            "completed,withdrawn" => (Some(ReportOutcome::Completed), true),
            "not_performed,withdrawn" => (Some(ReportOutcome::NotPerformed), true),
            other => {
                fault(
                    "instruction.state",
                    format!("state.{n}={other} is not a state of an instruction"),
                );
                (None, false)
            }
        };
        let text = a.pair(&format!("report.{n}")).filter(|t| !t.trim().is_empty());
        let report = match (outcome, text) {
            (Some(outcome), Some(text)) => Some(Report {
                outcome,
                text: text.to_string(),
            }),
            (Some(_), None) => {
                fault(
                    "instruction.report",
                    format!("state.{n}={state} needs report.{n} with the words of the report"),
                );
                None
            }
            (None, Some(_)) => {
                fault("instruction.report", format!("report.{n} stands at state.{n}={state}"));
                None
            }
            (None, None) => None,
        };
        activations.push(Activation { report, withdrawn });
    }
    let count = activations.len() as u32;
    for (key, _) in a.pairs() {
        if numbered(key).is_some_and(|n| n > count) {
            fault(
                "instruction.state",
                format!("{key} has no state before it: activations count from 1"),
            );
        }
    }
    if activations.iter().rev().skip(1).any(|a| !a.withdrawn) {
        fault(
            "instruction.state",
            "only the last activation may be not withdrawn".into(),
        );
    }
    let works = activations.last().map(|a| !a.withdrawn);
    match (kind, works) {
        // Typed by hand, or the kind changed in an editor: the work is open.
        (Some(MessageKind::Instruction), None) => activations.push(Activation::default()),
        (Some(MessageKind::Instruction), Some(false)) => fault(
            "instruction.state",
            format!(
                "kind=instruction, but its last state is withdrawn; add state.{}=open",
                count + 1
            ),
        ),
        (Some(MessageKind::Question) | None, Some(true)) => fault(
            "instruction.state",
            format!("state.{count} is not withdrawn, but the message is no instruction"),
        ),
        (None, Some(false)) => fault("message.kind", "a message with states needs kind=".into()),
        _ => {}
    }
    (kind, activations, faults)
}

/// Writes the kind and the activations of `m` over the attributes there.
pub fn write(a: &mut AttrList, m: &Message) {
    if m.author != Author::Person {
        return;
    }
    a.set_pair(
        "kind",
        m.kind.map(|k| match k {
            MessageKind::Question => "question",
            MessageKind::Instruction => "instruction",
        }),
    );
    for (i, x) in m.activations.iter().enumerate() {
        let n = i + 1;
        a.set_pair(&format!("state.{n}"), Some(&state_value(x)));
        a.set_pair(&format!("report.{n}"), x.report.as_ref().map(|r| r.text.as_str()));
    }
    let gone: Vec<String> = a
        .pairs()
        .filter(|(k, _)| numbered(k).is_some_and(|n| n as usize > m.activations.len()))
        .map(|(k, _)| k.to_string())
        .collect();
    gone.iter().for_each(|k| a.set_pair(k, None));
}
