//! Ordinary Markdown as a document (SPEC §3.1): its text is read as it is, nothing in it is
//! folio's, and what people say about it stays with the words through edits by hand.

use folio_core::markdown::{Checklist, Notes, Parsed, claims_folio, parse, parse_plain};
use folio_core::*;
use rstest::rstest;

const POLICY: Policy = Policy::standalone();

fn plain(src: &str) -> Parsed {
    parse_plain(src, &Notes::default())
}

fn blocks(p: &Parsed) -> Vec<(String, Option<String>, String)> {
    let of = |b: &'_ Block| (b.id.clone(), b.heading.clone(), b.text());
    p.doc.blocks.iter().map(of).collect()
}

/// What is kept after `op` on `src` with `notes`.
fn act(src: &str, notes: &Notes, op: Op) -> Notes {
    let p = parse_plain(src, notes);
    let mut doc = p.doc.clone();
    doc.settle_anchors();
    let after = apply(&doc, op, &POLICY).unwrap().document;
    p.notes(&after).unwrap()
}

fn ask(src: &str, notes: &Notes, block: &str, quote: &str) -> Notes {
    ask_nth(src, notes, block, quote, 0)
}

/// Asks about the `nth` place of `quote` in the text of the block, from 0.
fn ask_nth(src: &str, notes: &Notes, block: &str, quote: &str, nth: usize) -> Notes {
    let p = parse_plain(src, notes);
    let b = p.doc.block(block).unwrap();
    let text = b.text();
    let (at, _) = text.match_indices(quote).nth(nth).unwrap();
    let start = text[..at].chars().count();
    let range = CharRange {
        start,
        end: start + quote.chars().count(),
    };
    let op = Op::person(Kind::Ask {
        block: block.into(),
        thread: None,
        range: Some(range),
        text: format!("about {quote}?"),
        kind: MessageKind::Question,
    });
    act(src, notes, op)
}

/// Makes list `n` of the file a decision, and picks what the file or `pick` says.
fn agree(src: &str, notes: &Notes, n: usize, pick: Option<usize>) -> (Notes, String) {
    let p = parse_plain(src, notes);
    let list = &p.checklists()[n];
    let (kept, block) = p.agree(&p.doc, list).unwrap();
    let kept = match pick {
        Some(option) => act(
            src,
            &kept,
            Op::person(Kind::Pick {
                block: block.clone(),
                option,
                base: None,
            }),
        ),
        None => kept,
    };
    (kept, block)
}

fn decision(p: &Parsed, block: &str) -> Decision {
    p.doc.block(block).unwrap().content.decision().unwrap().clone()
}

/// Where thread `n` is: its block, its part and its words there.
fn at(src: &str, notes: &Notes, n: usize) -> (String, Option<PartKind>, String) {
    let p = parse_plain(src, notes);
    let mut doc = p.doc.clone();
    doc.settle_anchors();
    let a = &doc.threads[n].anchor;
    let text = doc.block(&a.block).and_then(|b| b.anchored_text(a)).unwrap();
    let words = text.chars().skip(a.start).take(a.end - a.start).collect();
    (a.block.clone(), a.part.as_ref().map(|p| p.kind), words)
}

fn found(src: &str, notes: &Notes, n: usize) -> Found {
    let doc = parse_plain(src, notes).doc;
    doc.find(&doc.threads[n].anchor)
}

#[test]
fn headings_start_blocks_and_the_text_before_them_is_one() {
    let p = plain("Before.\n\n# One\n\ntext\n\n## Two\nmore\n\n\n# One\n");
    let want = [
        ("top", None, "Before."),
        ("one", Some("One"), "text"),
        ("two", Some("Two"), "more"),
        ("one-2", Some("One"), ""),
    ];
    let want = want.map(|(id, heading, text)| (id.to_string(), heading.map(str::to_string), text.to_string()));
    assert_eq!(blocks(&p), want);
    assert!(p.ordinary() && !p.folio && p.diagnostics.is_empty());
}

#[rstest]
#[case::empty("", 0)]
#[case::blank("\n\n", 0)]
#[case::no_headings("just words", 1)]
#[case::bom("\u{feff}# A\n\nb", 1)]
#[case::bom_and_front("\u{feff}---\ntitle: T\n---\n# A\n", 1)]
#[case::only_front("---\ntitle: T\n---\n", 0)]
#[case::rule_first("---\nwords\n\n---\n\nmore\n", 1)]
#[case::crlf("# A\r\n\r\none\r\ntwo\r\n", 1)]
fn any_text_is_a_document_and_its_source_stays(#[case] src: &str, #[case] count: usize) {
    let p = plain(src);
    assert_eq!(p.source(), src);
    assert_eq!(p.doc.blocks.len(), count, "{:?}", p.doc.blocks);
    assert!(p.doc.blocks.iter().all(|b| !b.text().contains(['\r', '\u{feff}'])));
}

#[test]
fn folios_marks_are_words_of_ordinary_markdown() {
    let body = "q> not a question\n\na> not an answer\n\n\\q> as written\n\n- [ ] a {rec}\n- own: b";
    let p = plain(&format!("## A {{#a .decision by=person}}\n\n{body}\n"));
    let b = &p.doc.blocks[0];
    assert_eq!(b.heading.as_deref(), Some("A {#a .decision by=person}"));
    assert_eq!(b.text(), body);
    assert!(b.content.decision().is_none() && p.doc.threads.is_empty());
}

#[test]
fn headings_and_lists_in_code_are_text() {
    let p = plain("# A\n\n```md\n# no\n- [ ] a\n- [ ] b\n```\n\n    - [ ] c\n    - [ ] d\n");
    assert_eq!(p.doc.blocks.len(), 1);
    assert!(p.checklists().is_empty());
}

#[test]
fn the_persons_front_matter_is_theirs() {
    let p = plain("---\ntitle: Notes\nstate: done\ntldr: short\ntags: [a, b]\n---\n\nx\n");
    assert_eq!(p.doc.meta.title.as_deref(), Some("Notes"));
    assert!(!p.doc.done(), "the state is not a word of folio here");
    assert_eq!(p.doc.tldr, Tldr::default());
    assert_eq!(p.doc.blocks[0].text(), "x");
}

#[rstest]
#[case::folio("---\nfolio: 1\n---\n", true)]
#[case::newer("---\nfolio: 2\n---\n", true)]
#[case::quoted("---\n\"folio\": 2\n---\n", true)]
#[case::broken_yaml("---\nfolio: 1\ntitle: a: b\n---\n", true)]
#[case::never_closed("---\nfolio: 1\ntitle: x\n\n# A\n", true)]
#[case::after_a_blank_line("\n---\nfolio: 1\n---\n", true)]
#[case::bom("\u{feff}---\nfolio: 1\n---\n", true)]
#[case::nested("---\nmy:\n  folio: 1\n---\n", false)]
#[case::in_the_text("# A\n\n---\nfolio: 1\n---\n", false)]
#[case::other_front("---\ntitle: a\n---\n", false)]
#[case::empty("", false)]
fn a_file_that_names_folio_is_never_ordinary(#[case] src: &str, #[case] claims: bool) {
    assert_eq!(claims_folio(src), claims);
    assert!(claims || !parse(src).folio);
}

#[rstest]
#[case::words("- [ ] a\n- [x] b\n", 1)]
#[case::six("- [ ] 1\n- [ ] 2\n- [ ] 3\n- [ ] 4\n- [ ] 5\n- [ ] 6\n", 1)]
#[case::one("- [ ] a\n", 0)]
#[case::seven("- [ ] 1\n- [ ] 2\n- [ ] 3\n- [ ] 4\n- [ ] 5\n- [ ] 6\n- [ ] 7\n", 0)]
#[case::told_by_their_words("One?\n\n- [ ] y\n- [ ] n\n\nTwo?\n\n- [ ] y\n- [ ] n\n", 2)]
#[case::the_same_twice("- [ ] y\n- [ ] n\n\n<!-- -->\n\n- [ ] y\n- [ ] n\n", 2)]
#[case::the_same_words_twice("Q?\n\n- [ ] y\n- [ ] n\n\nQ?\n\n- [ ] y\n- [ ] n\n", 0)]
fn lists_of_two_to_six_boxes_are_offered(#[case] src: &str, #[case] count: usize) {
    assert_eq!(plain(src).checklists().len(), count);
}

#[test]
fn until_the_person_agrees_a_list_is_text() {
    let src = "# Where?\n\n- [x] here\n- [ ] there\n";
    let p = plain(src);
    let want = [("here", true), ("there", false)];
    let list = &p.checklists()[0];
    let got: Vec<(&str, bool)> = list.options.iter().map(|o| (o.text.as_str(), o.marked)).collect();
    assert_eq!((list.block.as_str(), list.marked()), ("where", vec![0]));
    assert_eq!(got, want);
    assert!(p.doc.readiness(&POLICY).ready());
    let (kept, block) = agree(src, &Notes::default(), 0, None);
    let p = parse_plain(src, &kept);
    assert!(!p.doc.readiness(&POLICY).ready(), "now it waits for a choice");
    assert!(p.checklists().is_empty());
    assert_eq!(decision(&p, &block).chosen, None);
}

#[test]
fn a_decision_has_the_words_around_its_list_and_keeps_its_choice() {
    let src = "# Name\n\nHow to call it?\n\n- [ ] a) folio\n- [ ] b) quill\n\nBoth are short.\n";
    let (kept, block) = agree(src, &Notes::default(), 0, Some(1));
    let json = serde_json::to_string(&kept).unwrap();
    let kept: Notes = serde_json::from_str(&json).unwrap();
    let d = decision(&parse_plain(src, &kept), &block);
    assert_eq!(
        (d.question.as_str(), d.reason.as_str()),
        ("How to call it?", "Both are short.")
    );
    assert_eq!((d.options[1].label.as_str(), d.text().as_str()), ("b", "quill"));
    assert!(d.confirmed());
}

#[test]
fn two_decisions_of_a_section_are_two_blocks_and_keep_their_ids() {
    let src = "# S\n\nOne?\n\n- [ ] y\n- [ ] n\n\nTwo?\n\n- [ ] y\n- [ ] n\n\nend\n";
    let (kept, second) = agree(src, &Notes::default(), 1, Some(1));
    let (kept, first) = agree(src, &kept, 0, Some(0));
    assert_eq!((second.as_str(), first.as_str()), ("s", "s-2"));
    let p = parse_plain(src, &kept);
    let ids: Vec<&str> = p.doc.blocks.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["s-2", "s"]);
    assert_eq!(p.doc.blocks[0].heading.as_deref(), Some("S"));
    assert_eq!(
        (decision(&p, "s-2").question, decision(&p, "s-2").chosen),
        ("One?".into(), Some(0))
    );
    let d = decision(&p, "s");
    assert_eq!(
        (d.question.as_str(), d.chosen, d.reason.as_str()),
        ("Two?", Some(1), "end")
    );
}

#[test]
fn threads_go_with_their_words_into_a_decision_and_back() {
    let src = "# S\n\nWhich board?\n\n- [ ] a) one board\n- [ ] b) two boards\n\nThe old one stays.\n";
    let mut kept = Notes::default();
    for quote in ["Which", "two boards", "old one"] {
        kept = ask(src, &kept, "s", quote);
    }
    let whole = Op::person(Kind::Ask {
        block: "s".into(),
        thread: None,
        range: None,
        text: "all?".into(),
        kind: MessageKind::Question,
    });
    kept = act(src, &kept, whole);
    let (kept, _) = agree(src, &kept, 0, None);
    let part = |k, w: &str| ("s".to_string(), Some(k), w.to_string());
    assert_eq!(at(src, &kept, 0), part(PartKind::Question, "Which"));
    assert_eq!(at(src, &kept, 1), part(PartKind::OptionText, "two boards"));
    assert_eq!(at(src, &kept, 2), part(PartKind::Reason, "old one"));
    assert_eq!(found(src, &kept, 3), Found::WholeBlock { block: "s".into() });
    // The list is another one now: it is text again, and so are the places.
    let edited = src.replace("one board", "one desk");
    let saved = parse_plain(src, &kept);
    let kept = saved.notes(&saved.doc).unwrap();
    for (n, quote) in ["Which", "two boards", "old one"].iter().enumerate() {
        assert_eq!(at(&edited, &kept, n), ("s".to_string(), None, quote.to_string()));
    }
}

#[test]
fn an_edited_list_is_text_again_and_its_choice_is_kept() {
    let src = "# S\n\nPick.\n\n- [ ] a\n- [ ] b\n";
    let (kept, _) = agree(src, &Notes::default(), 0, Some(1));
    let edited = src.replace("- [ ] b", "- [ ] c");
    let p = parse_plain(&edited, &kept);
    assert!(p.doc.blocks[0].content.decision().is_none());
    let lost = &p.lost_choices()[0];
    assert_eq!(
        (lost.question.as_str(), lost.chosen, lost.ambiguous),
        ("Pick.", Some(1), false)
    );
    assert_eq!(p.checklists().len(), 1, "it may be made a decision again");
    // A write in between keeps it, and the old list brings it back.
    let kept = p.notes(&p.doc).unwrap();
    let p = parse_plain(src, &kept);
    assert_eq!((decision(&p, "s").chosen, p.lost_choices().len()), (Some(1), 0));
}

#[test]
fn a_new_decision_never_takes_the_id_of_a_lost_one() {
    let old = "# Fruit\n\nPick.\n\n- [ ] apple\n- [ ] pear\n";
    let (kept, first) = agree(old, &Notes::default(), 0, Some(1));
    let edited = old.replace("pear", "plum");
    let (kept, second) = agree(&edited, &kept, 0, Some(0));
    assert_eq!((first.as_str(), second.as_str()), ("fruit", "fruit-2"));
    let p = parse_plain(&edited, &kept);
    let lost = &p.lost_choices()[0];
    assert_eq!((lost.block.as_str(), lost.chosen), ("fruit", Some(1)));
    assert_eq!(decision(&p, "fruit-2").chosen, Some(0));
    // The second list is lost as well: a third decision takes the id of neither.
    let third = old.replace("pear", "fig");
    let (all, id) = agree(&third, &kept, 0, None);
    assert_eq!(id, "fruit-3");
    let lost = parse_plain(&third, &all).lost_choices();
    let ids: Vec<&str> = lost.iter().map(|l| l.block.as_str()).collect();
    assert_eq!(ids, ["fruit", "fruit-2"]);
    // Both lists are in the file.
    let both = format!("{edited}\nOr.\n\n- [ ] apple\n- [ ] pear\n");
    let p = parse_plain(&both, &kept);
    assert!(p.lost_choices().is_empty());
    let of = |id: &str| {
        let d = decision(&p, id);
        (d.text(), d.chosen)
    };
    assert_eq!(of("fruit"), ("pear".to_string(), Some(1)));
    assert_eq!(of("fruit-2"), ("apple".to_string(), Some(0)));
}

/// `nth`: which place of the quote in the text of the section the person asks about; `want`:
/// where it is in the text of the option, `None` when it is not a word of it.
#[rstest]
#[case::the_box("- [x] fix\n- [ ] no\n", "x", 1, Some(2))]
#[case::the_label("- [ ] api) api server\n- [ ] web) site\n", "api", 1, Some(0))]
#[case::twice_first("- [ ] api) api server, api client\n- [ ] web) site\n", "api", 1, Some(0))]
#[case::twice_second("- [ ] api) api server, api client\n- [ ] web) site\n", "api", 2, Some(12))]
#[case::only_some_have_a_label("- [ ] api) api server\n- [ ] site\n", "api", 1, Some(5))]
#[case::a_label_that_is_text("- [ ] api) api server\n- [ ] site\n", "api", 0, Some(0))]
#[case::the_same_label("- [ ] api) api server\n- [ ] api) site\n", "api", 1, Some(5))]
#[case::the_second_option("- [ ] a) one\n- [ ] b) bob\n", "b", 1, Some(0))]
#[case::on_the_next_line("- [ ] api) of\n  the api\n- [ ] web) site\n", "api", 1, Some(7))]
#[case::label_alone_on_its_line("- [ ] api)\n  api server\n- [ ] web) site\n", "api", 1, Some(0))]
#[case::wide_letters("- [ ] апи) апи сервера\n- [ ] веб) сайт\n", "апи", 1, Some(0))]
#[case::crlf("- [ ] api) of\r\n  the api\r\n- [ ] web) site\r\n", "api", 1, Some(7))]
#[case::in_the_box("- [x] fix\n- [ ] no\n", "x", 0, None)]
#[case::in_the_label("- [ ] api) api server\n- [ ] web) site\n", "api", 0, None)]
#[case::from_the_label_on("- [ ] api) api server\n- [ ] web) site\n", "api) api", 0, None)]
fn a_thread_in_an_option_does_not_count_the_box_or_the_label(
    #[case] list: &str,
    #[case] quote: &str,
    #[case] nth: usize,
    #[case] want: Option<usize>,
    #[values(None, Some(0), Some(1))] pick: Option<usize>,
) {
    let src = format!("# S\n\nPick.\n\n{list}");
    let kept = ask_nth(&src, &Notes::default(), "s", quote, nth);
    let (kept, _) = agree(&src, &kept, 0, pick);
    match (found(&src, &kept, 0), want) {
        (Found::At(t), Some(start)) => {
            assert_eq!(t.part.map(|p| p.kind), Some(PartKind::OptionText));
            assert_eq!((t.start, t.end), (start, start + quote.chars().count()));
        }
        (Found::Orphaned, None) => {}
        (got, _) => panic!("{got:?}"),
    }
}

#[test]
fn a_thread_on_a_label_is_back_when_the_list_is_text_again() {
    let src = "# S\n\nPick.\n\n- [ ] api) api server\n- [ ] web) site\n";
    let (kept, _) = agree(src, &ask(src, &Notes::default(), "s", "api"), 0, Some(0));
    let kept: Notes = serde_json::from_str(&serde_json::to_string(&kept).unwrap()).unwrap();
    assert_eq!(found(src, &kept, 0), Found::Orphaned);
    let edited = src.replace("site", "page");
    let Found::At(t) = found(&edited, &kept, 0) else {
        panic!("the label is a word of the text");
    };
    assert_eq!((t.part, t.start), (None, "Pick.\n\n- [ ] ".len()));
}

#[rstest]
#[case::moved_options("# S\n\nPick.\n\n- [ ] b\n- [ ] a\n", Some(0))]
#[case::moved_section("# T\n\nPick.\n\n- [x] a\n- [ ] b\n", Some(1))]
#[case::another_question("# S\n\nTake one.\n\n- [ ] a\n- [ ] b\n", Some(1))]
#[case::text_above("# S\n\nNew.\n\nPick.\n\n- [ ] a\n- [ ] b\n", Some(1))]
fn a_choice_follows_its_list(#[case] now: &str, #[case] chosen: Option<usize>) {
    let (kept, _) = agree("# S\n\nPick.\n\n- [ ] a\n- [ ] b\n", &Notes::default(), 0, Some(1));
    let p = parse_plain(now, &kept);
    let d = p
        .doc
        .blocks
        .iter()
        .find_map(|b| b.content.decision())
        .expect("a decision");
    assert_eq!(d.chosen, chosen);
    assert_eq!(d.text(), "b");
}

#[test]
fn a_choice_never_goes_to_the_same_options_of_another_question() {
    let src = "# S\n\nOne?\n\n- [ ] y\n- [ ] n\n\nTwo?\n\n- [ ] y\n- [ ] n\n";
    let (kept, _) = agree(src, &Notes::default(), 0, Some(0));
    let p = parse_plain("# S\n\nTwo?\n\n- [ ] y\n- [ ] n\n", &kept);
    assert!(p.doc.blocks[0].content.decision().is_none());
    assert_eq!(p.lost_choices().len(), 1);
    let twice = format!("{src}\nOne?\n\n- [ ] y\n- [ ] n\n");
    let lost = parse_plain(&twice, &kept).lost_choices();
    assert!(lost[0].ambiguous && lost[0].chosen == Some(0));
}

#[test]
fn edits_by_hand_keep_places_that_are_certain_and_tell_the_others() {
    let src = "# A\n\nKeep the board in a file near the code.\n\n# B\n\nother words\n";
    let kept = ask(src, &Notes::default(), "a", "board");
    let moved = "# New\n\nintro\n\n# A renamed\n\nWe keep the board in a file near the code.\n";
    assert_eq!(at(moved, &kept, 0), ("a-renamed".into(), None, "board".into()));
    let gone = "# A\n\nNothing of it.\n\n# B\n\nother words\n";
    assert_eq!(found(gone, &kept, 0), Found::Orphaned);
    let twice = "# A\n\n1. Keep the board in a file near the code.\n2. Keep the board in a file near the code.\n";
    assert_eq!(found(twice, &kept, 0), Found::Ambiguous { count: 2 });
    assert_eq!(kept.threads[0].messages[0].text, "about board?");
}

#[test]
fn a_list_that_changed_since_it_was_seen_is_not_agreed_on() {
    let p = plain("- [ ] a\n- [ ] b\n");
    let seen: Checklist = p.checklists().remove(0);
    let now = plain("- [ ] a\n- [x] b\n");
    let e = now.agree(&now.doc, &seen).unwrap_err();
    assert!(matches!(e, Error::Stale { .. }), "{e:?}");
}

#[test]
fn an_op_that_changes_the_text_is_refused() {
    let p = plain("# A\n\nold\n");
    let mut doc = p.doc.clone();
    doc.blocks[0].content = Content::Text { text: "new".into() };
    assert_eq!(p.notes(&doc).unwrap_err().rule(), "ordinary");
    assert!(parse("---\nfolio: 1\n---\n").notes(&Document::default()).is_err());
}
