//! Rules of threads and suggestions (SPEC §2, §4; CM decision 257).

mod common;

use common::*;
use folio_core::*;

fn answer(thread: u32, to: Option<MessageId>, words: &str) -> Op {
    Op::agent(Kind::Answer {
        thread: t(thread),
        to,
        text: words.into(),
    })
}

fn q(thread: u32, n: u32) -> MessageId {
    MessageId::new(t(thread), n)
}

#[test]
fn a_question_keeps_its_quote_and_holds_cm_until_answered() {
    let cm = Policy::cm();
    let d = ok(&written(None, &cm), ask("goal", 5, 11, "why?"), &cm);
    let thread = &d.threads[0];
    assert_eq!(thread.id.as_str(), "t0001");
    assert_eq!(thread.anchor.quote, "Drafts");
    assert_eq!(thread.anchor.prefix, "Keep ");
    assert_eq!(d.readiness(&cm).open_threads, [t(1)]);
    assert!(
        d.readiness(&Policy::standalone()).ready(),
        "standalone allows open threads at Done"
    );
    let d = ok(&d, answer(1, None, "Because."), &cm);
    assert_eq!(d.threads[0].messages[1].in_reply_to, Some(q(1, 1)));
    assert!(d.readiness(&cm).ready());
}

#[test]
fn a_question_outside_the_block_text_is_refused() {
    let policy = Policy::cm();
    let d = written(None, &policy);
    assert_eq!(
        apply(&d, ask("goal", 3, 99, "?"), &policy).unwrap_err().rule(),
        "ask.range"
    );
    assert_eq!(
        apply(&d, ask("nope", 0, 1, "?"), &policy).unwrap_err().rule(),
        "no_block"
    );
}

#[test]
fn a_repeated_answer_to_the_same_question_is_a_noop() {
    let policy = Policy::standalone();
    let d = ok(&written(None, &policy), ask("goal", 0, 4, "why?"), &policy);
    let d = ok(&d, answer(1, Some(q(1, 1)), "Because."), &policy);
    let again = apply(&d, answer(1, Some(q(1, 1)), "Because."), &policy).unwrap();
    assert!(again.noop);
    assert_eq!(again.document, d);
    let err = apply(&d, answer(1, Some(q(1, 2)), "x"), &policy).unwrap_err();
    assert_eq!(err.rule(), "answer.to", "an answer answers a question");
    assert_eq!(
        apply(&d, answer(1, Some(q(1, 9)), "x"), &policy).unwrap_err().rule(),
        "no_message"
    );
}

#[test]
fn a_closed_thread_takes_no_messages_until_reopened() {
    let policy = Policy::standalone();
    let d = ok(&written(None, &policy), ask("goal", 0, 4, "why?"), &policy);
    let d = ok(&d, Op::person(Kind::CloseThread { thread: t(1) }), &policy);
    assert_eq!(d.open_threads().count(), 0);
    assert_eq!(
        apply(&d, answer(1, None, "x"), &policy).unwrap_err().rule(),
        "thread.closed"
    );
    let d = ok(&d, Op::agent(Kind::ReopenThread { thread: t(1) }), &policy);
    assert!(apply(&d, answer(1, None, "x"), &policy).is_ok());
}

fn suggested(words: &str) -> (Document, SuggestionId) {
    let policy = Policy::standalone();
    let d = ok(&written(None, &policy), ask("p1", 2, 7, "a table?"), &policy);
    let s = Op::agent(Kind::Suggest {
        thread: t(1),
        id: None,
        to: Some(q(1, 1)),
        base: version(&d, "p1"),
        text: words.into(),
    });
    let d = ok(&d, s, &policy);
    let id = d.threads[0].suggestions[0].id.clone();
    (d, id)
}

fn accept(d: &Document, id: &SuggestionId) -> Op {
    let (_, s) = d.suggestion(id).unwrap();
    Op::person(Kind::Accept {
        suggestion: id.clone(),
        base: s.base,
    })
}

#[test]
fn an_accepted_suggestion_replaces_the_anchored_words() {
    let policy = Policy::standalone();
    let (d, id) = suggested("row");
    assert_eq!(id.as_str(), "s0001");
    assert!(d.open_threads().next().is_none(), "a suggestion answers the question");
    let c = apply(&d, accept(&d, &id), &policy).unwrap();
    assert_eq!(c.document.block("p1").unwrap().text(), "A row per Draft.");
    assert!(c.text_changed);
    assert_eq!(c.document.threads[0].anchor.quote, "row");
    assert_eq!(c.document.suggestion(&id).unwrap().1.status, SuggestionStatus::Accepted);
    let again = apply(&c.document, accept(&d, &id), &policy).unwrap_err();
    assert_eq!(again.rule(), "suggestion.decided");
}

#[test]
fn a_suggestion_goes_stale_when_its_block_changes() {
    let policy = Policy::standalone();
    let (d, id) = suggested("row");
    let d = ok(&d, edit("p1", "A table per Draft, with an index."), &policy);
    assert_eq!(d.suggestion(&id).unwrap().1.status, SuggestionStatus::Stale);
    let err = apply(&d, accept(&d, &id), &policy).unwrap_err();
    assert_eq!(err.exit_code(), ExitCode::PreconditionFailed);
}

#[test]
fn a_suggestion_on_an_ambiguous_or_orphaned_anchor_cannot_be_accepted() {
    let policy = Policy::standalone();
    let (mut d, id) = suggested("row");
    // The thread's words are gone from where the suggestion was made: no widening.
    d.threads[0].anchor.quote = "chair".into();
    assert_eq!(
        apply(&d, accept(&d, &id), &policy).unwrap_err().rule(),
        "suggestion.anchor"
    );
    let reanchor = Op::person(Kind::Reanchor {
        thread: t(1),
        range: Some(CharRange { start: 2, end: 7 }),
        block: None,
        base: None,
    });
    let d = ok(&d, reanchor, &policy);
    assert!(apply(&d, accept(&d, &id), &policy).is_ok());
}

#[test]
fn a_rejected_suggestion_is_kept_for_the_result() {
    let policy = Policy::standalone();
    let (d, id) = suggested("row");
    let d = ok(&d, Op::person(Kind::Reject { suggestion: id.clone() }), &policy);
    assert_eq!(d.block("p1").unwrap().text(), "A table per Draft.");
    let out = d.outcome();
    assert_eq!(out.suggestions[0].status, SuggestionStatus::Rejected);
}

fn quoting(text: &str, blocks: &[&str], of: Option<MessageId>, say: Op) -> Op {
    Op::person(Kind::Quoting {
        selected: Selected {
            text: text.into(),
            blocks: blocks.iter().map(ToString::to_string).collect(),
            of,
        },
        say: Box::new(say.kind),
    })
}

#[test]
fn a_question_on_words_of_two_blocks_holds_the_first_and_keeps_all_the_words() {
    let cm = Policy::cm();
    let d = written(None, &cm);
    let ids: Vec<String> = d.blocks.iter().map(|b| b.id.clone()).collect();
    let words = "Drafts\n\nand a » \"second\" block";
    let blocks = ["goal", "nowhere", &ids[1], "goal"];
    let d = ok(&d, quoting(words, &blocks, None, ask("goal", 5, 11, "why?")), &cm);
    let t = &d.threads[0];
    assert_eq!((t.block(), t.anchor.quote.as_str()), ("goal", "Drafts"));
    let selected = t.messages[0].selected.as_ref().unwrap();
    assert_eq!(selected.text, words);
    assert_eq!(
        selected.blocks,
        ["goal", &ids[1]],
        "a block that is gone is not in the list"
    );
    assert_eq!(d.outcome().open_threads[0].selected.as_ref(), Some(selected));
}

#[test]
fn a_reply_quotes_words_of_a_message_that_is_there() {
    let cm = Policy::cm();
    let reply = |text: &str| {
        Op::person(Kind::Reply {
            thread: t(1),
            text: text.into(),
            kind: MessageKind::Question,
        })
    };
    let d = ok(&written(None, &cm), ask("goal", 5, 11, "why?"), &cm);
    let d = ok(&d, answer(1, None, "Because it is simple."), &cm);
    let d = ok(&d, quoting("simple", &[], Some(q(1, 2)), reply("How simple?")), &cm);
    let m = &d.threads[0].messages[2];
    assert_eq!(m.selected.as_ref().unwrap().of, Some(q(1, 2)));
    for wrong in [
        quoting("simple", &[], Some(q(1, 9)), reply("How?")),
        quoting(" \n", &[], None, reply("How?")),
        quoting("simple", &[], None, Op::person(Kind::Reopen)),
        Op {
            by: Author::Agent,
            ..quoting("simple", &[], None, reply("How?"))
        },
    ] {
        assert!(apply(&d, wrong, &cm).is_err());
    }
}
