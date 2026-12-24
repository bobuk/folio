//! Anchors that say little: with no context at all, as CM's comments and old files have them, and
//! short words around the end of a paragraph.

use folio_core::markdown::parse;
use folio_core::{Anchor, Document, Found, Resolution};
use proptest::prelude::*;
use rstest::rstest;

/// The document of blocks `a`, `b` and so on. Their text goes in as it is, so that it may start
/// with an empty item or cell.
fn doc(texts: &[&str]) -> Document {
    let heads: String = ('a'..)
        .take(texts.len())
        .map(|id| format!("## {id} {{#{id}}}\n\nx\n\n"))
        .collect();
    let mut doc = parse(&format!("---\nfolio: 1\n---\n\n{heads}")).doc;
    for (b, text) in doc.blocks.iter_mut().zip(texts) {
        b.content = folio_core::Content::Text { text: text.to_string() };
    }
    doc
}

/// An anchor with no context, `start` characters into the text of block `a`.
fn bare(quote: &str, start: usize) -> Anchor {
    Anchor {
        quote: quote.to_string(),
        start,
        end: start + quote.chars().count(),
        ..Anchor::whole("a")
    }
}

/// The anchor of the words between `[` and `]`, and the text without these marks.
fn on(text: &str) -> Anchor {
    let (before, rest) = text.split_once('[').unwrap();
    let (quote, after) = rest.split_once(']').unwrap();
    let start = before.chars().count();
    let end = start + quote.chars().count();
    Anchor::capture("a", &format!("{before}{quote}{after}"), start, end).unwrap()
}

#[rstest]
#[case::the_first("kk one kk two kk", 0)]
#[case::in_the_middle("one kk two kk", 4)]
#[case::the_last("one kk two kk", 11)]
#[case::the_last_line("- one kk\n- two kk", 6)]
fn repeated_words_with_no_context_are_ambiguous_also_at_the_end(#[case] text: &str, #[case] start: usize) {
    let count = text.matches("kk").count();
    assert_eq!(doc(&[text]).find(&bare("kk", start)), Found::Ambiguous { count });
    assert_eq!(bare("kk", start).resolve(text), Resolution::Ambiguous { count });
}

#[test]
fn words_with_no_context_that_are_there_once_are_found_and_get_one() {
    for text in ["one kk", "one kk two"] {
        let mut d = doc(&[text]);
        let found = d.find(&bare("kk", 4));
        let t = found.target().unwrap();
        assert_eq!((t.start, t.end, t.exact), (4, 6, false), "nothing around it says so");
        let anchor = d.anchor_at(t).unwrap();
        assert_eq!(anchor.prefix, "one ");
        assert!(d.find(&anchor).target().unwrap().exact);
        assert!(!d.settle_anchors(), "a document with no threads stays");
    }
}

/// The end of a paragraph is no evidence for an anchor that does not know what was there.
#[test]
fn words_with_no_context_from_inside_a_text_do_not_go_to_the_end_of_another() {
    let quote = "kkkkkkkk llllllll mmmmmmmm";
    let d = doc(&["zz yy", &format!("one {quote}")]);
    assert_eq!(d.find(&bare(quote, 9)), Found::Orphaned);
    // It was the whole text, so it may be a whole paragraph now.
    let d = doc(&["zz yy", &format!("one\n\n{quote}")]);
    assert_eq!(d.find(&bare(quote, 0)).block(), Some("b"));
}

#[test]
fn changed_words_with_no_context_are_not_found_at_the_end_of_a_text() {
    let d = doc(&["one kkkkkkkk mmmm"]);
    assert_eq!(d.find(&bare("kkkkkkkk llll", 9)), Found::Orphaned);
}

#[rstest]
#[case::an_empty_cell("|  | b |\n|---|---|\n| c | d |")]
#[case::an_empty_item("-\n- item")]
#[case::an_empty_heading("#\n\ntext")]
#[case::an_empty_code_block("```\n```\n\ntext")]
fn a_text_that_starts_with_nothing_has_no_place_for_short_words(#[case] now: &str) {
    for quote in ["a\n\nb", "yes\n\nno"] {
        assert_eq!(
            on(&format!("[{quote}]")).resolve(now),
            Resolution::Orphaned,
            "{quote:?}"
        );
    }
}

/// The context is all there, and of the quote only the end of the paragraph is. In the last case
/// one letter of two stays, 50 percent: the end of the paragraph does not lift it over 60.
#[rstest]
#[case::the_words_are_gone("aaaa bbbb\n\ncccc dddd")]
#[case::other_words_are_there("aaaa bbbb x\n\ny cccc dddd")]
#[case::half_of_one_quote_is_there("aaaa bbbb k\n\ny cccc dddd")]
fn the_end_of_a_paragraph_alone_is_not_the_quote(#[case] now: &str) {
    for quote in ["k\n\nl", "yes\n\nno"] {
        let a = on(&format!("aaaa bbbb [{quote}] cccc dddd"));
        assert_eq!(a.resolve(now), Resolution::Orphaned, "{quote:?}");
    }
}

#[test]
fn words_around_the_end_of_a_paragraph_are_found_when_most_of_them_stay() {
    let a = on("aaaa bbbb [yes sir\n\nno] cccc dddd");
    let now = "aaaa bbbb yes sir\n\nnow cccc dddd";
    let Resolution::Resolved { start, end } = a.resolve(now) else {
        panic!("{:?}", a.resolve(now));
    };
    assert_eq!(&now[start..end], "yes sir\n\nnow");
}

fn pieces() -> impl Strategy<Value = String> {
    let some = vec![
        "a",
        "b",
        "yes",
        "no",
        "é",
        "字",
        " ",
        " ",
        "\n",
        "\n\n",
        "\n\n",
        "- ",
        "\n- ",
        "# ",
        "\n|  | a |\n|---|---|\n",
        "**",
        "`",
        "```\n",
        ".",
        "—",
        "&amp;",
        "[a](b)",
    ];
    prop::collection::vec(prop::sample::select(some), 1..14).prop_map(|all| all.concat())
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, cases: 2000, ..ProptestConfig::default() })]

    /// Whatever the texts are, a place has characters and is inside its text.
    #[test]
    fn a_place_is_never_empty_or_outside_its_text(
        before in pieces(), now in pieces(), beside in pieces(), x in 0usize..60, y in 0usize..60, known in any::<bool>(),
    ) {
        let n = before.chars().count();
        let (start, end) = ((x % n).min(y % n), (x % n).max(y % n) + 1);
        let mut anchor = Anchor::capture("a", &before, start, end).unwrap();
        if !known {
            anchor = bare(&anchor.quote, start);
        }
        let d = doc(&[&now, &beside]);
        if let Found::At(t) = d.find(&anchor) {
            let long = d.block(&t.block).unwrap().text().chars().count();
            prop_assert!(t.start < t.end && t.end <= long, "{:?} of {}", t, long);
        }
    }
}
