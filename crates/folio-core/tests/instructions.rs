//! Instructions of the person (SPEC §2, §3): who may change what (`ops`), what the outcome
//! lists (`outcome`), messages older than the kinds (`legacy`) and the file format (`format`).

mod common;
#[path = "instructions/format.rs"]
mod format;
#[path = "instructions/legacy.rs"]
mod legacy;
#[path = "instructions/ops.rs"]
mod ops;
#[path = "instructions/outcome.rs"]
mod outcome;

use common::{ok, t, written};
use folio_core::*;

pub const POLICY: Policy = Policy::standalone();

pub fn msg(thread: u32, n: u32) -> MessageId {
    MessageId::new(t(thread), n)
}

pub fn ask(words: &str, kind: MessageKind) -> Op {
    Op::person(Kind::Ask {
        thread: None,
        block: "goal".into(),
        range: None,
        text: words.into(),
        kind,
    })
}

pub fn reply(thread: u32, words: &str, kind: MessageKind) -> Op {
    Op::person(Kind::Reply {
        thread: t(thread),
        text: words.into(),
        kind,
    })
}

pub fn answer(to: MessageId, words: &str) -> Op {
    Op::agent(Kind::Answer {
        thread: to.thread.clone(),
        to: Some(to),
        text: words.into(),
    })
}

pub fn set_kind(message: MessageId, kind: MessageKind) -> Op {
    Op::person(Kind::SetKind { message, kind })
}

pub fn instruct(message: MessageId) -> Op {
    set_kind(message, MessageKind::Instruction)
}

pub fn withdraw(message: MessageId) -> Op {
    set_kind(message, MessageKind::Question)
}

fn report(message: MessageId, activation: u32, outcome: ReportOutcome, text: &str) -> Op {
    Op::agent(Kind::Report {
        message,
        activation,
        report: Report {
            outcome,
            text: text.into(),
        },
    })
}

pub fn completed(message: MessageId, activation: u32, text: &str) -> Op {
    report(message, activation, ReportOutcome::Completed, text)
}

pub fn not_performed(message: MessageId, activation: u32, text: &str) -> Op {
    report(message, activation, ReportOutcome::NotPerformed, text)
}

pub fn close(thread: u32) -> Op {
    Op::person(Kind::CloseThread { thread: t(thread) })
}

pub fn done() -> Op {
    Op::person(Kind::Done { at: 100 })
}

/// A ready document with the ops applied.
pub fn after(ops: impl IntoIterator<Item = Op>) -> Document {
    then(&written(None, &POLICY), ops)
}

pub fn then(d: &Document, ops: impl IntoIterator<Item = Op>) -> Document {
    ops.into_iter().fold(d.clone(), |d, op| ok(&d, op, &POLICY))
}

/// The document with one open instruction, `t0001.1`.
pub fn instructed() -> Document {
    after([ask("Drop the second table.", MessageKind::Instruction)])
}

pub fn state(d: &Document, id: &MessageId) -> Option<InstructionState> {
    d.thread(&id.thread).unwrap().message(id).unwrap().instruction_state()
}

pub fn refused(d: &Document, op: Op) -> Error {
    let e = apply(d, op, &POLICY).unwrap_err();
    assert!(!e.to_string().is_empty());
    e
}
