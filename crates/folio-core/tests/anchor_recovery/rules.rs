//! The limits of the lookup, each at its number and one step under it. The words are runs of one
//! letter, so every percent can be counted by hand.

use folio_core::lookup::{
    EDITED_CONTEXT, EDITED_WORDS, LEAD, LONG_LETTERS, LONG_WORDS, MOVED_CONTEXT, MOVED_EDITED, MOVED_EDITED_LETTERS,
    MOVED_LETTERS, SAME_CONTEXT, SURE_LETTERS,
};
use folio_core::markdown::parse;
use folio_core::{Anchor, Document, Found, Part, PartKind, Resolution};
use proptest::prelude::*;
use rstest::rstest;

/// Nine words that agree with nothing: further than any context is compared.
const FAR: &str = "zz yy xx ww vv uu tt ss rr";

fn doc(blocks: &[(&str, &str)]) -> Document {
    let text: String = blocks
        .iter()
        .map(|(id, text)| format!("## {id} {{#{id}}}\n\n{text}\n\n"))
        .collect();
    parse(&format!("---\nfolio: 1\n---\n\n{text}")).doc
}

/// The anchor of the words between `[` and `]`.
fn on(text: &str) -> Anchor {
    let start = text.find('[').unwrap();
    let end = text.find(']').unwrap() - 1;
    let plain = text.replace(['[', ']'], "");
    let at = |i: usize| plain[..i].chars().count();
    Anchor::capture("a", &plain, at(start), at(end)).unwrap()
}

/// The words `a` is on in the blocks `now`, with their block, or how it is refused.
fn found(a: &Anchor, now: &[(&str, &str)]) -> Result<(String, String), &'static str> {
    let d = doc(now);
    match d.find(a) {
        Found::At(t) => {
            let text = d.block(&t.block).unwrap().text();
            Ok((t.block, text.chars().skip(t.start).take(t.end - t.start).collect()))
        }
        Found::Ambiguous { .. } => Err("ambiguous"),
        Found::Orphaned => Err("orphaned"),
        other => panic!("{other:?}"),
    }
}

fn here(before: &str, after: &str) -> Result<String, &'static str> {
    found(&on(before), &[("a", after)]).map(|(_, words)| words)
}

#[test]
fn the_limits_are_the_documented_ones() {
    assert_eq!((SAME_CONTEXT, LONG_WORDS, LONG_LETTERS, SURE_LETTERS), (25, 3, 12, 30));
    assert_eq!((EDITED_WORDS, EDITED_CONTEXT, LEAD), (60, 75, 20));
    assert_eq!((MOVED_CONTEXT, MOVED_LETTERS), (50, 20));
    assert_eq!((MOVED_EDITED, MOVED_EDITED_LETTERS), (70, 16));
}

/// The context counts 24: 16 letters and the two edges of the text, 4 each.
#[rstest]
#[case::six_of_24("aaaaa bbbbb cccccc [kkk]", "cccccc", Ok("kkk"))]
#[case::five_of_24("aaaaa bbbbbb ccccc [kkk]", "ccccc", Err("orphaned"))]
fn a_short_quote_needs_a_quarter_of_its_context(
    #[case] before: &str,
    #[case] stays: &str,
    #[case] want: Result<&str, &str>,
) {
    let after = format!("{FAR} {stays} kkk {FAR}");
    assert_eq!(here(before, &after), want.map(String::from));
}

/// 5 letters of 20 are 25 percent; 4 of 20 are 20.
#[rstest]
#[case::a_quarter("aaaaa bbbbb [kkk] ccccc ddddd", "ddddd", false)]
#[case::less("aaaaaa bbbbb [kkk] ccccc dddd", "dddd", true)]
fn a_short_quote_is_found_in_a_text_written_anew(#[case] before: &str, #[case] left: &str, #[case] is: bool) {
    let got = here(before, &format!("{left} {FAR} {FAR} kkk {FAR} {FAR}"));
    assert_eq!(got, if is { Ok("kkk".into()) } else { Err("orphaned") });
}

#[rstest]
#[case::three_words_and_12_letters("kkkk llll mmmm", true)]
#[case::eleven_letters("kkkk llll mmm", false)]
#[case::two_words("kkkkkk llllll", false)]
fn a_long_quote_is_found_with_another_context(#[case] quote: &str, #[case] stays: bool) {
    // 8 of the 20 letters around it are still in the text, less than half of either side.
    let after = format!("{FAR} {quote} {FAR} aaaa {FAR} cccc {FAR}");
    let got = here(&format!("aaaa bbbbbb [{quote}] cccc dddddd"), &after);
    assert_eq!(got, if stays { Ok(quote.to_string()) } else { Err("orphaned") });
}

/// 12 letters of 20 and 20 are 60 percent; 13 of 22 and 22 are 59.
#[rstest]
#[case::sixty(12, 8, true)]
#[case::fifty_nine(13, 9, false)]
fn changed_words_agree_by_sixty_percent(#[case] same: usize, #[case] other: usize, #[case] is: bool) {
    let (k, l, m) = ("k".repeat(same), "l".repeat(other), "m".repeat(other));
    let got = here(
        &format!("aaaa bbbb [{k} {l}] cccc dddd"),
        &format!("aaaa bbbb {k} {m} cccc dddd"),
    );
    assert_eq!(got, if is { Ok(format!("{k} {m}")) } else { Err("orphaned") });
}

/// Each side keeps 24 characters: four words with 20 letters. The farthest one is lost.
#[rstest]
#[case::seventy_five("aaaaa bbbbb ccccc ddddd", true)]
#[case::seventy("aaaaaa bbbbb ccccc dddd", false)]
fn both_sides_of_changed_words_agree_by_three_quarters(#[case] around: &str, #[case] is: bool) {
    let near = around.split_once(' ').unwrap().1;
    let before = format!("{FAR} {around} [kkkkkk llll] eeee ffff {FAR}");
    let got = here(&before, &format!("{FAR} {near} kkkkkk mmmm eeee ffff {FAR}"));
    assert_eq!(got, if is { Ok("kkkkkk mmmm".into()) } else { Err("orphaned") });
}

/// Of 42 letters of context the first place has 38: 90 percent. The second has 30 (71) or 29 (69).
#[rstest]
#[case::nineteen("dddd fffffffff", "eeeeeeee", false)]
#[case::twenty_one("dddd eeeeeeee", "fffffffff", true)]
fn the_best_place_leads_by_twenty(#[case] near: &str, #[case] lost: &str, #[case] is: bool) {
    let (p, s) = ("aaaa bbbbbbbb ccccccccc", &format!("{near} {lost}"));
    let before = format!("{FAR} {p} [kkkk] {s} {FAR}");
    let near = p.replace("aaaa", "qqqq");
    let second = s.replace(lost, "q");
    let after = format!("{FAR} {near} kkkk {second} {FAR} {FAR} {near} kkkk {s} {FAR}");
    let d = doc(&[("a", &after)]);
    let last = after.rfind("kkkk").unwrap();
    match d.find(&on(&before)) {
        Found::At(t) => assert!(is && t.start == last, "{t:?}"),
        other => assert!(!is && other == Found::Ambiguous { count: 2 }, "{other:?}"),
    }
}

#[rstest]
#[case::twenty("aaaaa bbbbb [ccccc] ddddd", true)]
#[case::nineteen("aaaaa bbbbb [ccccc] dddd", false)]
fn a_move_to_another_block_needs_twenty_letters(#[case] before: &str, #[case] is: bool) {
    let paragraph = before.replace(['[', ']'], "");
    let got = found(&on(before), &[("a", "zz yy"), ("b", &format!("xx ww\n\n{paragraph}"))]);
    let want = Ok(("b".to_string(), "ccccc".to_string()));
    assert_eq!(got, if is { want } else { Err("orphaned") });
}

#[rstest]
#[case::half(11, 11, true)]
#[case::less_than_half(12, 10, false)]
fn both_sides_agree_by_half_in_another_block(#[case] far: usize, #[case] near: usize, #[case] is: bool) {
    let (a, b) = ("a".repeat(far), "b".repeat(near));
    let before = format!("{FAR} {a} {b} [kkkk llll] cccc dddd {FAR}");
    let after = format!("{FAR} {b} kkkk llll cccc dddd {FAR}");
    let got = found(&on(&before), &[("a", "zz yy"), ("b", &after)]);
    let want = Ok(("b".to_string(), "kkkk llll".to_string()));
    assert_eq!(got, if is { want } else { Err("orphaned") });
}

/// 14 letters of 20 and 20 are 70 percent; 9 of 13 and 13 are 69.
#[rstest]
#[case::seventy(14, 6, "bbbbbbbbbbbb", true)]
#[case::sixty_nine(9, 4, "bbbbbbbbbbbb", false)]
#[case::fifteen_letters_around(14, 6, "bbbbbbbbbbb", false)]
fn changed_words_in_another_block_agree_more(
    #[case] same: usize,
    #[case] other: usize,
    #[case] beside: &str,
    #[case] is: bool,
) {
    let (k, l, m) = ("k".repeat(same), "l".repeat(other), "m".repeat(other));
    let got = found(
        &on(&format!("aaaa [{k} {l}] {beside}")),
        &[("a", "zz yy"), ("b", &format!("xx ww\n\naaaa {k} {m} {beside}"))],
    );
    let want = Ok(("b".to_string(), format!("{k} {m}")));
    assert_eq!(got, if is { want } else { Err("orphaned") });
}

/// 30 letters are sure; 29 are another sentence when the old neighbours stand elsewhere.
#[rstest]
#[case::thirty("kkkkkkkkkk llllllllll mmmmmmmmmm", true)]
#[case::twenty_nine("kkkkkkkkkk llllllllll mmmmmmmmm", false)]
fn a_shorter_quote_is_not_found_away_from_its_old_neighbours(#[case] quote: &str, #[case] is: bool) {
    let after = format!("{FAR} aaaa bbbb cccc dddd {FAR} {quote} {FAR}");
    let got = here(&format!("{FAR} aaaa bbbb [{quote}] cccc dddd {FAR}"), &after);
    assert_eq!(got, if is { Ok(quote.to_string()) } else { Err("orphaned") });
}

#[test]
fn the_offsets_of_an_anchor_never_choose_between_places() {
    let line = "aaaaaaaa bbbbbbbb cccccccc kk dddddddd eeeeeeee ffffffff.";
    let text = format!("{line} {line} {line}");
    for at in text.match_indices("kk").map(|(i, _)| i) {
        let a = Anchor::capture("a", &text, at, at + 2).unwrap();
        assert_eq!(a.resolve(&text), Resolution::Ambiguous { count: 3 }, "at {at}");
    }
    let bare = Anchor {
        prefix: String::new(),
        suffix: String::new(),
        ..Anchor::capture("a", "kk and kk", 0, 2).unwrap()
    };
    assert_eq!(bare.resolve("kk and kk"), Resolution::Ambiguous { count: 2 });
    assert_eq!(bare.resolve("one kk"), Resolution::Resolved { start: 4, end: 6 });
}

#[test]
fn a_whole_block_thread_stays_at_its_block() {
    let d = doc(&[("a", "All of it is new."), ("b", "The old words.")]);
    assert_eq!(d.find(&Anchor::whole("a")), Found::WholeBlock { block: "a".into() });
    assert_eq!(d.find(&Anchor::whole("gone")), Found::Orphaned);
}

#[test]
fn a_part_is_never_another_part_or_block() {
    let text = "Which paper is kind to the printer and cheap this year?";
    let a = Anchor::capture_part("d", Part::of(PartKind::Question), text, 15, 34).unwrap();
    let head = "### 1. Paper {#d .decision waits=norec}\n\n";
    let options = "- [ ] a) white\n- [ ] b) grey\n";
    let src = format!("---\nfolio: 1\n---\n\n{head}Which?\n\n{options}\n{text}\n\n## N {{#n}}\n\n{text}\n");
    let d = parse(&src).doc;
    assert_eq!(d.block("d").unwrap().content.decision().unwrap().reason, text);
    assert_eq!(d.find(&a), Found::Orphaned);
}

#[test]
fn markup_that_stands_whole_in_the_place_goes_with_it() {
    let a = on("Read [the opening guide] first.");
    let now = "Read the [opening guide](guide.md) first.";
    assert_eq!(found(&a, &[("a", now)]).unwrap().1, "the [opening guide](guide.md)");
    let a = on("Read the [opening guide] first.");
    assert_eq!(found(&a, &[("a", now)]).unwrap().1, "opening guide", "the link stays");
}

/// A sentence of a few templates, so that neighbours read almost the same.
fn sentence() -> impl Strategy<Value = String> {
    let who = prop::sample::select(vec!["The clerk", "A driver", "The cook", "Every guest"]);
    let does = prop::sample::select(vec!["checks", "moves", "counts", "cleans"]);
    let what = prop::sample::select(vec![
        "the old boxes",
        "the new boxes",
        "the small lamps",
        "a green door",
    ]);
    let when = prop::sample::select(vec!["in the morning", "in the evening", "before lunch", "on Friday"]);
    (who, does, what, when).prop_map(|(a, b, c, d)| format!("{a} {b} {c} {d}."))
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, max_global_rejects: 100_000, ..ProptestConfig::default() })]

    /// Where the words of an unchanged text have a context of their own, they are found there.
    #[test]
    fn unchanged_text_gives_the_same_place_or_says_it_is_repeated(
        all in prop::collection::vec(sentence(), 1..12), a in 0usize..400, b in 0usize..400,
    ) {
        let text = all.join(" ");
        let n = text.len();
        let (a, b) = (a % n, b % n);
        let (start, end) = (a.min(b), a.max(b) + 1);
        let anchor = Anchor::capture("a", &text, start, end).unwrap();
        match anchor.resolve(&text) {
            Resolution::Resolved { start: s, end: e } => prop_assert_eq!((s, e), (start, end)),
            Resolution::Ambiguous { count } => {
                prop_assert!(count > 1 && text.matches(&anchor.quote).count() > 1);
            }
            other => prop_assert!(false, "{:?}", other),
        }
    }

    /// A sentence that is gone is not found in a neighbour that reads almost the same, in its
    /// block or in another one.
    #[test]
    fn a_deleted_sentence_is_never_found_in_one_like_it(
        all in prop::collection::btree_set(sentence(), 3..12), i in 0usize..12, item in any::<bool>(),
    ) {
        let all: Vec<String> = all.into_iter().collect();
        let i = i % all.len();
        gone(&all, i, 0..all[i].len(), item)?;
    }

    /// Nor are some words of it, when the neighbours end in other words.
    #[test]
    fn deleted_words_are_never_found_in_a_neighbour_like_them(
        all in prop::collection::btree_set(sentence(), 3..8), i in 0usize..8, item in any::<bool>(),
        first in 0usize..4, last in 0usize..3,
    ) {
        let ends = ["at the gate", "by the river", "under the roof", "near our school", "for the fair", "with two friends", "without a word", "until winter"];
        let all: Vec<String> = all.iter().zip(ends).map(|(s, end)| s.replace('.', &format!(" {end}."))).collect();
        let i = i % all.len();
        let spaces: Vec<usize> = all[i].match_indices(' ').map(|(x, _)| x).collect();
        let (start, end) = (spaces[first] + 1, spaces[spaces.len() - 1 - last]);
        prop_assume!(start < end && all.iter().filter(|s| s.contains(&all[i][start..end])).count() == 1);
        gone(&all, i, start..end, item)?;
    }
}

/// Takes sentence `i` away and looks for the words `quote` of it.
fn gone(all: &[String], i: usize, quote: std::ops::Range<usize>, item: bool) -> Result<(), TestCaseError> {
    let text = |all: &[String]| {
        if item {
            format!("- {}", all.join("\n- "))
        } else {
            all.join(" ")
        }
    };
    let before = text(all);
    let at = before.find(&all[i]).unwrap();
    let anchor = Anchor::capture("a", &before, at + quote.start, at + quote.end).unwrap();
    let mut left = all.to_vec();
    left.remove(i);
    let got = found(&anchor, &[("a", &text(&left)), ("b", &text(&left[..1]))]);
    prop_assert!(got.is_err(), "{:?} for {:?} of {}", got, anchor.quote, before);
    Ok(())
}

#[test]
fn a_sign_or_an_edge_beside_the_words_tells_no_place_from_another() {
    let now = here("Copying [notes] is easy.", "Many notes, old notes.");
    assert_eq!(now, Err("ambiguous"));
}
