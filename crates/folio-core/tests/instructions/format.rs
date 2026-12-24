//! Kinds, states and reports in the file (SPEC §3): they go through it whole, an op rewrites
//! only the id line it is about, and what does not read is said.

use folio_core::markdown::{Severity, canonical, parse, render_new};
use proptest::prelude::*;
use rstest::rstest;

use super::*;

const BASE: &str = "---
folio: 1
# a comment the person keeps
title: Черновики
owner: someone
---

## Цель {#goal .wide note=\"keep me\"}

Хранить черновики рядом с кодом.

q> {#t0001.1 «рядом с кодом»   at=18 mood=\"calm now\" kind=instruction state.1=open}
q>  Убери вторую таблицу — «совсем».
q> {#t0001.2   colour=blue}
q> Старое сообщение без вида.
a> {#t0001.3 re=t0001.2}
a> Понятно.
q> {#t0001.4 kind=question flag}
q> А когда?

## План {#p1}

Одна таблица.
";

fn variant(crlf: bool, bom: bool, final_newline: bool) -> String {
    let mut s = BASE.to_string();
    if !final_newline {
        s.pop();
    }
    if crlf {
        s = s.replace('\n', "\r\n");
    }
    if bom {
        s.insert(0, '\u{feff}');
    }
    s
}

const REPORT: &str = "Убрал «совсем»: {p1}, \"кавычки\" и a=b\\c.\n\nВторая строка\tс табом.";

type Case = (fn() -> Op, &'static str, &'static str);

/// An op, the line it owns and what stands there after it.
const CASES: [Case; 5] = [
    (
        || completed(msg(1, 1), 1, REPORT),
        "t0001.1",
        "q> {#t0001.1 «рядом с кодом» at=18 mood=\"calm now\" kind=instruction state.1=completed \
         report.1=\"Убрал «совсем»: {p1}, \\\"кавычки\\\" и a=b\\\\c.\\n\\nВторая строка\\tс табом.\"}",
    ),
    (
        || withdraw(msg(1, 1)),
        "t0001.1",
        "q> {#t0001.1 «рядом с кодом» at=18 mood=\"calm now\" kind=question state.1=withdrawn}",
    ),
    (
        || instruct(msg(1, 2)),
        "t0001.2",
        "q> {#t0001.2 colour=blue kind=instruction state.1=open}",
    ),
    (
        || instruct(msg(1, 4)),
        "t0001.4",
        "q> {#t0001.4 kind=instruction flag state.1=open}",
    ),
    (
        || close(1),
        "t0001.1",
        "q> {#t0001.1 «рядом с кодом» at=18 mood=\"calm now\" kind=instruction state.1=open closed}",
    ),
];

#[rstest]
fn an_op_on_an_instruction_rewrites_only_its_id_line(
    #[values(false, true)] crlf: bool,
    #[values(false, true)] bom: bool,
    #[values(false, true)] final_newline: bool,
    #[values(0, 1, 2, 3, 4)] case: usize,
) {
    let src = variant(crlf, bom, final_newline);
    let p = parse(&src);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    assert_eq!(p.print(&p.doc), src, "unchanged prints the source");
    let (op, id, line) = CASES[case];
    let new = then(&p.doc, [op()]);
    let out = p.write(&new).unwrap();
    let mark = format!("{{#{id}");
    let want: Vec<&str> = src
        .split_inclusive('\n')
        .map(|l| if l.contains(&mark) { line } else { l })
        .collect();
    let got: Vec<&str> = out
        .split_inclusive('\n')
        .map(|l| {
            if l.contains(&mark) {
                l.trim_end_matches(['\r', '\n'])
            } else {
                l
            }
        })
        .collect();
    assert_eq!(got, want);
    assert_eq!(out.matches('\n').count(), src.matches('\n').count());
    assert_eq!(out.matches("\r\n").count(), src.matches("\r\n").count());
    assert_eq!(canonical(&parse(&out).doc), canonical(&new));
}

#[rstest]
fn a_new_message_writes_its_kind_and_leaves_the_others(
    #[values(false, true)] crlf: bool,
    #[values(MessageKind::Question, MessageKind::Instruction)] kind: MessageKind,
) {
    let src = variant(crlf, false, false);
    let p = parse(&src);
    let out = p.write(&then(&p.doc, [reply(1, "Ещё одно.", kind)])).unwrap();
    let eol = if crlf { "\r\n" } else { "\n" };
    let attrs = match kind {
        MessageKind::Question => "kind=question",
        MessageKind::Instruction => "kind=instruction state.1=open",
    };
    let added = format!("q> {{#t0001.5 {attrs}}}{eol}q> Ещё одно.{eol}");
    assert_eq!(out.replacen(&added, "", 1), src);
    assert!(out.contains(&added), "{out}");
}

#[test]
fn the_whole_history_goes_through_the_file() {
    let ops = [
        completed(msg(1, 1), 1, REPORT),
        withdraw(msg(1, 1)),
        instruct(msg(1, 1)),
        withdraw(msg(1, 1)),
        instruct(msg(1, 1)),
        not_performed(msg(1, 1), 3, "Нет второй таблицы."),
    ];
    let mut p = parse(&variant(true, true, false));
    for op in ops {
        let new = then(&p.doc, [op]);
        p = parse(&p.write(&new).unwrap());
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        assert_eq!(canonical(&p.doc), canonical(&new));
        let whole = parse(&render_new(&new));
        assert_eq!(whole.doc.threads, p.doc.threads, "a new file holds it too");
    }
    let line = p.source().lines().find(|l| l.contains("{#t0001.1")).unwrap();
    assert!(line.contains("state.1=completed,withdrawn report.1=\"Убрал"), "{line}");
    assert!(
        line.contains("state.2=withdrawn state.3=not_performed report.3=\"Нет второй таблицы.\""),
        "{line}"
    );
    let i = &p.doc.outcome().instructions[0];
    assert_eq!((i.activation, i.history.len()), (3, 2));
    assert_eq!(i.history[0].report.as_ref().unwrap().text, REPORT);
}

#[test]
fn an_instruction_marked_by_hand_is_open() {
    let src = BASE.replace(" state.1=open", "");
    let p = parse(&src);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    assert_eq!(state(&p.doc, &msg(1, 1)), Some(InstructionState::Open));
    assert_eq!(p.print(&p.doc), src);
    let out = p.write(&then(&p.doc, [completed(msg(1, 1), 1, "Убрал.")])).unwrap();
    assert!(
        out.contains("kind=instruction state.1=completed report.1=Убрал.}"),
        "{out}"
    );
}

#[rstest]
#[case("kind=instruction state.1=ready", "instruction.state", Severity::Error)]
#[case("kind=instruction state.1=completed", "instruction.report", Severity::Error)]
#[case(
    "kind=instruction state.1=not_performed report.1=\" \"",
    "instruction.report",
    Severity::Error
)]
#[case("kind=instruction state.1=open report.1=x", "instruction.report", Severity::Error)]
#[case("kind=instruction state.1=open state.2=open", "instruction.state", Severity::Error)]
#[case("kind=instruction state.2=open", "instruction.state", Severity::Error)]
#[case("kind=instruction state.1=withdrawn", "instruction.state", Severity::Error)]
#[case("kind=question state.1=open", "instruction.state", Severity::Error)]
#[case("state.1=withdrawn", "message.kind", Severity::Error)]
#[case("kind=instuction", "message.kind", Severity::Warning)]
fn check_names_attributes_that_do_not_read(#[case] attrs: &str, #[case] rule: &str, #[case] severity: Severity) {
    let src = BASE.replace("kind=instruction state.1=open", attrs);
    let p = parse(&src);
    let found = p.diagnostics.iter().find(|d| d.rule == rule);
    let d = found.unwrap_or_else(|| panic!("no {rule}: {:?}", p.diagnostics));
    assert_eq!((d.severity, d.line), (severity, 12), "{d:?}");
    assert_eq!(p.print(&p.doc), src);
}

#[test]
fn a_message_whose_kind_does_not_read_is_kept_as_work() {
    let src = "---\nfolio: 1\n---\n\n## A {#goal}\n\nx\n\nq> {#t0001.1 kind=instuction}\nq> Drop it.\n";
    let out = parse(src).doc.outcome();
    assert_eq!(out.inherited.len(), 1);
}

fn activation() -> impl Strategy<Value = Activation> {
    let outcome = prop_oneof![Just(ReportOutcome::Completed), Just(ReportOutcome::NotPerformed)];
    let text = "(\\PC|\n|\t|\r){0,20}[a-zа-я»\"}]";
    let report = prop::option::of((outcome, text).prop_map(|(outcome, text)| Report { outcome, text }));
    (report, any::<bool>()).prop_map(|(report, withdrawn)| Activation { report, withdrawn })
}

proptest! {
    /// Any history an op can leave reads back from the file as it was.
    #[test]
    fn any_history_round_trips(mut all in prop::collection::vec(activation(), 0..5), n in 1u32..3) {
        let last = all.len().saturating_sub(1);
        for a in &mut all[..last] {
            a.withdrawn = true;
        }
        let mut d = parse(BASE).doc;
        let m = &mut d.threads[0].messages[n as usize - 1];
        let works = all.last().is_some_and(|a| !a.withdrawn);
        m.kind = Some(if works { MessageKind::Instruction } else { MessageKind::Question });
        m.activations = all;
        let p = parse(&render_new(&d));
        prop_assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        prop_assert_eq!(&p.doc.threads, &d.threads);
        let over = parse(&parse(BASE).write(&d).unwrap());
        prop_assert_eq!(&over.doc.threads, &d.threads);
    }
}
