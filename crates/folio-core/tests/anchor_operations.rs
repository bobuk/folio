//! What may be done with a thread whose words moved (SPEC §2): a suggestion is accepted only
//! where the person was shown it, a thread is anchored again by the words picked now, and no
//! move brings a stale suggestion back. Every rule is checked again after a save and a reload.

use folio_core::markdown::{Severity, canonical, parse};
use folio_core::{
    Anchor, CharRange, Document, Error, Found, Kind, Op, PartKind, PartRange, Policy, Suggestion, SuggestionId,
    SuggestionStatus, ThreadId, apply,
};
use rstest::rstest;

const FILE: &str = "---\nfolio: 1\n---\n\n## Kitchen {#a}\n\nThe baker tests a new oven during the first week.\n\nOrder flour on Monday.\n\n## Shop {#b}\n\nThe counter opens at seven.\n\n### 1. Paper {#d .decision waits=norec}\n\nWhich paper do we order?\n\n- [ ] a) plain sheets\n- [ ] b) recycled sheets\n\nThe grey one is cheaper.\n";

fn t(n: u32) -> ThreadId {
    ThreadId::from_number(n).unwrap()
}

fn run(d: &Document, op: Op) -> Result<Document, Error> {
    apply(d, op, &Policy::standalone()).map(|c| c.document)
}

fn range(d: &Document, block: &str, words: &str) -> CharRange {
    let text = d.block(block).unwrap().text();
    let start = text[..text.find(words).unwrap()].chars().count();
    CharRange {
        start,
        end: start + words.chars().count(),
    }
}

/// A thread on `words` of block `a` with a question, an answer and a suggestion `new`.
fn suggested(words: &str, new: &str) -> (Document, SuggestionId) {
    let d = parse(FILE).doc;
    let ask = Op::person(Kind::Ask {
        thread: None,
        block: "a".into(),
        range: Some(range(&d, "a", words)),
        text: "Which one?".into(),
        kind: Default::default(),
    });
    let d = run(&d, ask).unwrap();
    let answer = Op::agent(Kind::Answer {
        thread: t(1),
        to: None,
        text: "The big one.".into(),
    });
    let d = run(&d, answer).unwrap();
    let suggest = Op::agent(Kind::Suggest {
        thread: t(1),
        id: None,
        to: None,
        base: d.block("a").unwrap().content_version(),
        text: new.into(),
    });
    let d = run(&d, suggest).unwrap();
    let id = d.threads[0].suggestions[0].id.clone();
    (d, id)
}

fn status(d: &Document) -> SuggestionStatus {
    d.threads[0].suggestions[0].status
}

fn accept(d: &Document, id: &SuggestionId) -> Result<Document, Error> {
    let base = d.suggestion(id).unwrap().1.base;
    run(
        d,
        Op::person(Kind::Accept {
            suggestion: id.clone(),
            base,
        }),
    )
}

/// `d` written over the file it came from, and read again.
fn reloaded(d: &Document) -> Document {
    let p = parse(FILE);
    let back = parse(&p.write(d).unwrap());
    assert!(!back.diagnostics.iter().any(|x| x.severity == Severity::Error));
    back.doc
}

/// The words of the block `a` by hand, as an editor leaves them: no op, so no status changes.
fn by_hand(d: &Document, block: &str, text: &str) -> Document {
    let mut d = d.clone();
    let b = d.blocks.iter_mut().find(|b| b.id == block).unwrap();
    b.content = folio_core::Content::Text { text: text.into() };
    d
}

fn reanchor(block: Option<&str>, range: Option<CharRange>, d: &Document) -> Op {
    let to = block.unwrap_or("a");
    Op::person(Kind::Reanchor {
        thread: t(1),
        range,
        block: block.map(String::from),
        base: d.block(to).map(|b| b.content_version()),
    })
}

/// Thread, messages, activations and suggestions, without the place and the status.
fn history(d: &Document) -> (ThreadId, Vec<folio_core::Message>, Vec<(SuggestionId, String)>) {
    let x = &d.threads[0];
    let s = |s: &Suggestion| (s.id.clone(), s.text.clone());
    (x.id.clone(), x.messages.clone(), x.suggestions.iter().map(s).collect())
}

#[test]
fn an_accepted_suggestion_replaces_the_quoted_words_and_nothing_else() {
    let (d, id) = suggested("a new oven", "the old oven");
    for d in [d.clone(), reloaded(&d)] {
        let done = accept(&d, &id).unwrap();
        assert_eq!(
            done.block("a").unwrap().text(),
            "The baker tests the old oven during the first week.\n\nOrder flour on Monday."
        );
        assert_eq!(done.threads[0].anchor.quote, "the old oven");
        assert_eq!(done.block("b"), d.block("b"));
    }
}

#[test]
fn a_suggestion_made_after_the_words_changed_replaces_the_words_as_they_are() {
    let (d, _) = suggested("a new oven", "x");
    let text = "The baker tests a *new* oven during the first week.\n\nOrder flour on Monday.";
    let mut d = by_hand(&d, "a", text);
    d.threads[0].suggestions[0].base = d.block("a").unwrap().content_version();
    d.threads[0].suggestions[0].text = "both ovens".into();
    let id = d.threads[0].suggestions[0].id.clone();
    let done = accept(&d, &id).unwrap();
    assert_eq!(
        done.block("a").unwrap().text(),
        "The baker tests both ovens during the first week.\n\nOrder flour on Monday."
    );
}

#[rstest]
#[case::ambiguous(
    "So the baker tests a new oven during the first week.\n\nNo, the baker tests a new oven during the first week."
)]
#[case::orphaned("Order flour on Monday.")]
fn an_uncertain_place_refuses_the_suggestion_and_changes_nothing(#[case] text: &str) {
    let (d, id) = suggested("a new oven", "the old oven");
    let mut d = by_hand(&d, "a", text);
    // Made on this very text, so only the place is in question.
    d.threads[0].suggestions[0].base = d.block("a").unwrap().content_version();
    for d in [d.clone(), reloaded(&d)] {
        assert!(d.find(&d.threads[0].anchor).uncertain());
        let before = d.clone();
        assert_eq!(accept(&d, &id).unwrap_err().rule(), "suggestion.anchor");
        assert_eq!(d, before);
        assert_eq!(status(&d), SuggestionStatus::Proposed);
    }
}

#[test]
fn a_changed_block_refuses_the_suggestion() {
    let (d, id) = suggested("a new oven", "the old oven");
    let d = by_hand(
        &d,
        "a",
        "The baker tests a new oven during the first week. Then we rest.",
    );
    for d in [d.clone(), reloaded(&d)] {
        assert!(matches!(accept(&d, &id), Err(Error::Stale { .. })));
    }
}

#[test]
fn a_stale_suggestion_stays_stale_when_the_block_reads_as_it_did() {
    let (d, id) = suggested("a new oven", "the old oven");
    let text = d.block("a").unwrap().text();
    let edit = |d: &Document, text: &str| {
        let op = Kind::Edit {
            block: "a".into(),
            base: None,
            text: text.into(),
        };
        run(d, Op::person(op)).unwrap()
    };
    let d = edit(&edit(&d, "Other words."), &text);
    assert_eq!(status(&d), SuggestionStatus::Stale);
    for d in [d.clone(), reloaded(&d)] {
        assert!(matches!(accept(&d, &id), Err(Error::Stale { .. })));
    }
}

/// Block `b` gets the very text, heading and all, that the suggestion was made on in `a`.
fn twins() -> (Document, SuggestionId) {
    let (d, id) = suggested("a new oven", "the old oven");
    let mut d = by_hand(&d, "a", "Order flour on Monday.");
    let old = suggested("a new oven", "x").0.block("a").unwrap().clone();
    let b = d.blocks.iter_mut().find(|b| b.id == "b").unwrap();
    (b.content, b.heading) = (old.content, old.heading);
    assert_eq!(b.content_version(), d.threads[0].suggestions[0].base);
    (d, id)
}

#[test]
fn words_found_in_another_block_do_not_open_the_suggestion_there() {
    let (d, id) = twins();
    for d in [d.clone(), reloaded(&d)] {
        assert_eq!(
            d.find(&d.threads[0].anchor).block(),
            Some("b"),
            "the thread follows its words"
        );
        let before = d.clone();
        assert!(matches!(accept(&d, &id), Err(Error::Stale { .. })));
        assert_eq!(d, before);
    }
}

#[test]
fn a_move_never_brings_a_stale_suggestion_back_in_a_block_with_the_same_version() {
    let (d, id) = twins();
    let mut settled = d.clone();
    assert!(settled.settle_anchors());
    let by_person = run(&d, reanchor(Some("b"), Some(range(&d, "b", "a new oven")), &d)).unwrap();
    for moved in [settled, by_person] {
        for d in [moved.clone(), reloaded(&moved)] {
            assert_eq!(d.threads[0].block(), "b");
            assert_eq!(
                d.block("b").unwrap().content_version(),
                d.threads[0].suggestions[0].base
            );
            assert_eq!(status(&d), SuggestionStatus::Stale);
            assert!(matches!(accept(&d, &id), Err(Error::Stale { .. })));
        }
    }
}

#[test]
fn settling_changes_only_threads_whose_words_went_somewhere_for_certain() {
    let (d, _) = suggested("a new oven", "the old oven");
    let mut same = d.clone();
    assert!(!same.settle_anchors());
    assert_eq!(same, d);
    let mut lost = by_hand(&d, "a", "Order flour on Monday.");
    let anchor = lost.threads[0].anchor.clone();
    assert!(!lost.settle_anchors());
    assert_eq!(lost.threads[0].anchor, anchor, "the person still sees the old words");
    let text = "The baker tests a new gas oven during the first week.";
    let mut edited = by_hand(&d, "a", text);
    assert!(edited.settle_anchors());
    assert_eq!(edited.threads[0].anchor.quote, "a new gas oven");
    assert_eq!(history(&edited), history(&d));
    assert!(!edited.settle_anchors(), "once is enough");
}

#[test]
fn a_thread_moves_to_words_of_another_block_with_all_it_has() {
    let (d, _) = suggested("a new oven", "the old oven");
    let set = |kind| Kind::SetKind {
        message: d.threads[0].messages[0].id.clone(),
        kind,
    };
    let d = run(&d, Op::person(set(folio_core::MessageKind::Instruction))).unwrap();
    let d = run(&d, Op::person(Kind::CloseThread { thread: t(1) })).unwrap();
    let moved = run(&d, reanchor(Some("b"), Some(range(&d, "b", "at seven")), &d)).unwrap();
    assert_eq!(moved.threads[0].anchor.quote, "at seven");
    assert_eq!(moved.threads[0].block(), "b");
    let back = reloaded(&moved);
    assert_eq!(history(&back), history(&d));
    assert_eq!(back.threads[0].state, d.threads[0].state);
    assert_eq!(back.threads[0].open_instructions().count(), 1);
    assert_eq!(canonical(&back), canonical(&moved));
}

#[test]
fn words_picked_before_an_edit_are_refused_and_nothing_changes() {
    let (d, _) = suggested("a new oven", "the old oven");
    let op = reanchor(Some("b"), Some(range(&d, "b", "at seven")), &d);
    let now = by_hand(&d, "b", "On Sunday the counter opens at eight.");
    let before = now.clone();
    assert!(matches!(run(&now, op), Err(Error::Stale { .. })));
    assert_eq!(now, before);
    let gone = Kind::Reanchor {
        thread: t(1),
        range: None,
        block: Some("nowhere".into()),
        base: None,
    };
    assert_eq!(run(&d, Op::person(gone)).unwrap_err().rule(), "no_block");
}

#[test]
fn a_thread_moves_to_a_part_of_a_decision_only_while_the_words_are_there() {
    let (d, id) = suggested("a new oven", "the old oven");
    let decision = |d: &Document| d.block("d").unwrap().content.decision().unwrap().clone();
    let words = PartRange::of_option(&decision(&d), PartKind::OptionText, 1, CharRange { start: 0, end: 8 }).unwrap();
    let op = Op::person(Kind::ReanchorPart {
        thread: t(1),
        words,
        block: Some("d".into()),
    });
    let moved = run(&d, op.clone()).unwrap();
    let back = reloaded(&moved);
    let anchor = &back.threads[0].anchor;
    assert_eq!((anchor.block.as_str(), anchor.quote.as_str()), ("d", "recycled"));
    assert_eq!(anchor.part.as_ref().unwrap().option, decision(&back).options[1].id);
    assert!(matches!(back.find(anchor), Found::At(_)));
    assert_eq!(status(&back), SuggestionStatus::Stale);
    assert!(accept(&back, &id).is_err());
    let mut other = d.clone();
    let b = other.blocks.iter_mut().find(|b| b.id == "d").unwrap();
    let folio_core::Content::Decision(x) = &mut b.content else {
        panic!("a decision")
    };
    x.options[1].text = "grey sheets".into();
    assert_eq!(run(&other, op).unwrap_err().rule(), "part.option");
}

#[test]
fn an_old_reanchor_reads_as_it_did() {
    let old = r#"{"by":"agent","op":"reanchor","thread":"t0001","range":{"start":0,"end":3}}"#;
    let op: Op = serde_json::from_str(old).unwrap();
    assert_eq!(serde_json::to_string(&op).unwrap(), old);
    let (d, _) = suggested("a new oven", "the old oven");
    let d = run(&d, op).unwrap();
    assert_eq!(
        d.threads[0].anchor,
        Anchor::capture("a", &d.block("a").unwrap().text(), 0, 3).unwrap()
    );
}

#[test]
fn a_moved_thread_keeps_what_folio_does_not_know_in_its_id_lines() {
    let src = FILE.replace(
        "Order flour on Monday.\n",
        "Order flour on Monday.\n\nq> {#t0001.1 «a new oven» ctx=\"The baker tests |a new oven| during the first week.\" at=16 colour=red}\nq> Which?\na> {#t0001.2 re=t0001.1 tone=calm}\na> The big one.\n",
    );
    let p = parse(&src);
    let moved = run(
        &p.doc,
        reanchor(Some("b"), Some(range(&p.doc, "b", "at seven")), &p.doc),
    )
    .unwrap();
    let out = p.write(&moved).unwrap();
    assert!(
        out.contains("colour=red") && out.contains("re=t0001.1 tone=calm"),
        "{out}"
    );
    let shop = out.find("{#b}").unwrap();
    assert!(out.find("#t0001.1").unwrap() > shop);
}

#[test]
fn the_diagnostics_of_a_file_say_what_the_lookup_says() {
    let line =
        "q> {#t0001.1 «a new oven» ctx=\"The baker tests |a new oven| during the first week. \" at=16}\nq> Which?\n";
    let with = |kitchen: &str, shop: &str| {
        let src = format!("---\nfolio: 1\n---\n\n## Kitchen {{#a}}\n\n{kitchen}\n\n{line}\n## Shop {{#b}}\n\n{shop}\n");
        let p = parse(&src);
        let rules: Vec<&str> = p.diagnostics.iter().map(|d| d.rule).collect();
        assert_eq!(rules.is_empty(), !p.doc.find(&p.doc.threads[0].anchor).uncertain());
        rules
    };
    let home = "The baker tests a new oven during the first week.";
    assert!(with(home, "Open.").is_empty());
    assert!(
        with("Order flour.", home).is_empty(),
        "the words are in the other block"
    );
    assert_eq!(with("Order flour.", "Open."), ["anchor.orphaned"]);
    assert_eq!(with(&format!("{home}\n\n{home}"), "Open."), ["anchor.ambiguous"]);
}
