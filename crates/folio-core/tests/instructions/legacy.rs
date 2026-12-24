//! Messages older than the kinds: folio guesses nothing, and what nobody answered stays
//! work that remains (inherited), whatever else changes in the file.

use folio_core::markdown::parse;
use rstest::rstest;

use super::*;

const HEAD: &str = "---\nfolio: 1\n---\n\n## Goal {#goal}\n\nKeep drafts.\n\n";
const TAIL: &str = "\n## Plan {#p1}\n\nA table.\n";

const ALONE: &str = "q> {#t0001.1}\nq> Drop the table.\nq> {#t0001.2}\nq> And the index.\n";
const TWO_AFTER: &str = "q> {#t0001.1}\nq> Why?\na> {#t0001.2 re=t0001.1}\na> To keep them.\n\
                         q> {#t0001.3}\nq> Then rename it.\nq> {#t0001.4}\nq> Not today.\n";
const ANSWERED: &str = "q> {#t0001.1}\nq> Why?\nq> {#t0001.2}\nq> And how?\na> {#t0001.3 re=t0001.1}\na> So.\n";
const MIXED: &str = "q> {#t0001.1}\nq> Drop it.\nq> {#t0001.2 kind=question}\nq> When?\n\
                     q> {#t0001.3 kind=instruction state.1=open}\nq> Today.\nq> {#t0001.4}\nq> Or not.\n";

fn file(thread: &str, closed: bool) -> String {
    let thread = if closed {
        thread.replacen("{#t0001.1", "{#t0001.1 closed", 1)
    } else {
        thread.to_string()
    };
    format!("{HEAD}{thread}{TAIL}")
}

fn inherited(d: &Document) -> Vec<(String, String)> {
    let out = d.outcome();
    assert!(out.inherited.iter().all(|i| i.remaining && i.block == "goal"));
    assert!(
        out.inherited
            .iter()
            .all(|i| out.instructions.iter().all(|x| x.message != i.message)),
        "one message in both lists"
    );
    out.inherited
        .into_iter()
        .map(|i| (i.message.to_string(), i.text))
        .collect()
}

#[rstest]
#[case::no_agent(ALONE, &[("t0001.1", "Drop the table."), ("t0001.2", "And the index.")])]
#[case::several_after_the_agent(TWO_AFTER, &[("t0001.3", "Then rename it."), ("t0001.4", "Not today.")])]
#[case::all_before_the_agent(ANSWERED, &[])]
#[case::beside_explicit_kinds(MIXED, &[("t0001.1", "Drop it."), ("t0001.4", "Or not.")])]
fn messages_with_no_kind_after_the_agents_last_word_are_inherited_work(
    #[case] thread: &str,
    #[case] want: &[(&str, &str)],
    #[values(false, true)] closed: bool,
) {
    let want: Vec<_> = want.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let src = file(thread, closed);
    let p = parse(&src);
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    assert_eq!(p.doc.threads[0].closed(), closed);
    assert_eq!(p.print(&p.doc), src, "reading changes no byte");
    assert_eq!(inherited(&p.doc), want);

    // An edit of another block, then of this very thread: no kind appears, nothing is lost.
    let edit = Op::person(Kind::Edit {
        block: "p1".into(),
        base: None,
        text: "Two tables.".into(),
    });
    let turn = if closed {
        Kind::ReopenThread { thread: t(1) }
    } else {
        Kind::CloseThread { thread: t(1) }
    };
    let mut p = p;
    for op in [edit, Op::person(turn)] {
        let kinds = p.source().matches("kind=").count();
        let out = p.write(&then(&p.doc, [op])).unwrap();
        assert_eq!(out.matches("kind=").count(), kinds, "{out}");
        p = parse(&out);
        assert_eq!(inherited(&p.doc), want, "{out}");
    }
}

#[test]
fn a_new_question_in_an_old_thread_is_explicit_and_leaves_the_old_ones_inherited() {
    let p = parse(&file(ALONE, false));
    let d = then(&p.doc, [reply(1, "When?", MessageKind::Question)]);
    let p = parse(&p.write(&d).unwrap());
    assert_eq!(p.doc.threads[0].messages[2].kind, Some(MessageKind::Question));
    assert_eq!(inherited(&p.doc).len(), 2, "only the ones with no kind");
}

#[test]
fn a_kind_the_person_gives_moves_an_old_message_out_of_the_inherited_ones() {
    let d = parse(&file(ALONE, true)).doc;
    let d = then(&d, [instruct(msg(1, 1)), withdraw(msg(1, 2))]);
    assert!(inherited(&d).is_empty());
    let out = d.outcome();
    assert_eq!(
        out.instructions.len(),
        1,
        "a question that was none before is not withdrawn"
    );
    assert_eq!(
        (out.instructions[0].message.clone(), out.instructions[0].remaining),
        (msg(1, 1), true)
    );
}

#[test]
fn a_question_typed_with_no_id_line_is_inherited_too() {
    let p = parse(&format!("{HEAD}q> Drop it.\n{TAIL}"));
    assert_eq!(inherited(&p.doc), [("t0001.1".to_string(), "Drop it.".to_string())]);
    let edit = Op::person(Kind::Edit {
        block: "p1".into(),
        base: None,
        text: "Two tables.".into(),
    });
    let out = p.write(&then(&p.doc, [edit])).unwrap();
    assert!(out.contains("q> {#t0001.1}\nq> Drop it.\n"), "{out}");
}
