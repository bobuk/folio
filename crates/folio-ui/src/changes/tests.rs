//! The words of a comparison: nothing of either version is lost, and tables stand beside
//! themselves.

use folio_core::{Body, Choice, DecisionOption, Passage, Question};
use proptest::prelude::*;
use rstest::rstest;

use super::compare::*;
use crate::suggest::Piece::{self, *};

fn passage(heading: &str, text: &str) -> Passage {
    Passage {
        section: None,
        heading: (!heading.is_empty()).then(|| heading.to_owned()),
        body: Body::Text(text.into()),
    }
}

fn option(label: &str, text: &str) -> DecisionOption {
    DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    }
}

/// A table cell by cell: «same», «-gone», «+new»; a row or a column that went or came is marked.
fn drawn(t: &Table) -> Vec<String> {
    let sign = |p: Piece| match p {
        Same => "=",
        Gone => "-",
        New => "+",
    };
    let words = |w: &Words| {
        let all = w.pieces.iter().map(|(r, p)| match p {
            Same => w.line[r.clone()].to_owned(),
            p => format!("{}{}", sign(*p), &w.line[r.clone()]),
        });
        all.collect::<Vec<_>>().join("")
    };
    let columns = t.columns.iter().map(|p| sign(*p)).collect::<String>();
    let rows = t.rows.iter().map(|r| {
        let cells: Vec<_> = r.cells.iter().map(words).collect();
        format!("{} {}", sign(r.piece), cells.join("|"))
    });
    std::iter::once(columns).chain(rows).collect()
}

fn table(was: &str, now: &str) -> Vec<String> {
    match text(was, now).as_slice() {
        [Chunk::Table(t)] => drawn(t),
        other => panic!("not one table: {other:?}"),
    }
}

const WAS: &str = "| name | size |\n|---|---|\n| a | 1 |\n| b | 2 |";

#[rstest]
#[case::a_cell("| name | size |\n|---|---|\n| a | 1 |\n| b | 3 |", &["==", "= name|size", "= a|1", "= b|-2+3"])]
#[case::a_row_came_first("| name | size |\n|---|---|\n| z | 9 |\n| a | 1 |\n| b | 2 |", &["==", "= name|size", "+ +z|+9", "= a|1", "= b|2"])]
#[case::a_row_went("| name | size |\n|---|---|\n| b | 2 |", &["==", "= name|size", "- -a|-1", "= b|2"])]
#[case::a_column_came("| name | kind | size |\n|---|---|---|\n| a | x | 1 |\n| b | y | 2 |", &["=+=", "= name|+kind|size", "= a|+x|1", "= b|+y|2"])]
#[case::a_column_went("| size |\n|---|\n| 1 |\n| 2 |", &["-=", "= -name|size", "= -a|1", "= -b|2"])]
#[case::a_column_has_a_new_title("| name | bytes |\n|---|---|\n| a | 1 |\n| b | 2 |", &["==", "= name|-size+bytes", "= a|1", "= b|2"])]
#[case::a_row_and_a_column("| name | size | kind |\n|---|---|---|\n| b | 2 | y |\n| c | 3 | z |", &["==+", "= name|size|+kind", "- -a|-1|", "= b|2|+y", "+ +c|+3|+z"])]
fn cells_of_a_table_stand_beside_themselves(#[case] now: &str, #[case] want: &[&str]) {
    assert_eq!(table(WAS, now), want);
}

#[test]
fn a_table_stands_between_the_words_around_it() {
    let was = format!("Before it.\n\n{WAS}\n\nAfter it.");
    let now = "Before it all.\n\n| name | size |\n|---|---|\n| a | 5 |\n| b | 2 |\n\nAfter it.";
    let chunks = text(&was, now);
    let [Chunk::Words(a), Chunk::Table(t), Chunk::Words(b)] = chunks.as_slice() else {
        panic!("{chunks:?}");
    };
    assert_eq!((a.of(Gone), a.of(New)), (vec!["it."], vec!["it all."]));
    assert_eq!(drawn(t)[2], "= a|-1+5");
    assert_eq!((b.line.as_str(), b.changed()), ("After it.", false));
}

#[test]
fn a_new_table_stands_in_its_place_among_words_that_stayed() {
    let was = "First line.\n\nSecond line.";
    let now = format!("First line.\n\n{WAS}\n\nSecond line.");
    let chunks = text(was, &now);
    let [Chunk::Words(a), Chunk::Table(t), Chunk::Words(b)] = chunks.as_slice() else {
        panic!("{chunks:?}");
    };
    assert_eq!((a.line.as_str(), b.line.as_str()), ("First line.", "Second line."));
    assert!(!a.changed() && !b.changed());
    assert!(t.rows.iter().all(|r| r.piece == New));
    let back = text(&now, was);
    assert!(matches!(&back[1], Chunk::Table(t) if t.columns == [Gone, Gone]));
}

#[test]
fn a_decision_is_compared_part_by_part() {
    let was = Question {
        question: "Where to keep notes?".into(),
        options: vec![option("files", "Plain text."), option("a base", "One file.")],
        recommended: Some(Choice::Option("files".into())),
        choice: Some(Choice::Option("files".into())),
        reason: "Easy to read.".into(),
    };
    let now = Question {
        question: "Where to keep all notes?".into(),
        options: vec![option("files", "Plain Markdown."), option("a server", "Shared by all.")],
        recommended: Some(Choice::Option("a server".into())),
        choice: Some(Choice::Own("files".into())),
        reason: "Easy to read.".into(),
    };
    let side = |q: Question| Passage {
        section: None,
        heading: Some("Notes".into()),
        body: Body::Decision(q),
    };
    let c = Comparison::of(Some(&side(was)), Some(&side(now)));
    let [
        Part::Heading(h),
        Part::Question(q),
        Part::Options(o),
        Part::Recommended(r),
        Part::Choice(a),
        Part::Reason(why),
    ] = c.parts.as_slice()
    else {
        panic!("{c:?}");
    };
    assert!(!h.changed() && !why[0].changed());
    assert!(matches!(&q[0], Chunk::Words(w) if w.of(New) == ["all "] || w.of(New) == ["all"]));
    assert!(matches!(&o[0].text[0], Chunk::Words(w) if w.of(Gone) == ["text."] && w.of(New) == ["Markdown."]));
    assert_eq!(o.iter().map(|o| o.piece).collect::<Vec<_>>()[0], Same);
    assert_eq!((r.of(Gone), r.of(New)), (vec!["files"], vec!["a server"]));
    assert_eq!((a.of(Gone), a.of(New)), (vec!["files"], vec!["files"]), "an own answer");
}

#[test]
fn one_version_alone_is_whole() {
    let p = passage("Title", "Some words.\n\nMore.");
    for (c, piece) in [
        (Comparison::of(None, Some(&p)), New),
        (Comparison::of(Some(&p), None), Gone),
    ] {
        let [Part::Heading(h), Part::Text(t)] = c.parts.as_slice() else {
            panic!("{c:?}");
        };
        assert_eq!(h.of(piece), ["Title"]);
        assert!(matches!(&t[0], Chunk::Words(w) if w.of(piece) == ["Some words.\n\nMore."]));
    }
}

#[test]
fn only_other_spaces_are_no_changed_words() {
    let c = Comparison::of(Some(&passage("", "a b\nc")), Some(&passage("", "a b c")));
    assert!(!c.changed(), "{c:?}");
}

#[rstest]
#[case::came("one three", "one two three", &["two"])]
#[case::replaced("one two", "one 2", &["2"])]
#[case::went("one two three", "one three", &["one"])]
#[case::went_at_the_start("one two", "two", &["two"])]
#[case::all_went("one", "", &[])]
#[case::other_letters("слово раз", "слово", &["слово"])]
fn a_change_has_its_place_in_the_new_text(#[case] was: &str, #[case] now: &str, #[case] want: &[&str]) {
    let got: Vec<_> = places(was, now).into_iter().map(|r| now[r].trim()).collect();
    assert_eq!(got, want);
}

/// Every letter of one version of chunks, in its order.
fn letters(chunks: &[Chunk], other: Piece) -> String {
    let words = |w: &Words| -> String {
        let mine = w.pieces.iter().filter(|(_, p)| *p != other);
        mine.map(|(r, _)| &w.line[r.clone()]).collect()
    };
    let all: String = chunks
        .iter()
        .map(|c| match c {
            Chunk::Words(w) => words(w),
            Chunk::Table(t) => t.rows.iter().flat_map(|r| &r.cells).map(words).collect(),
        })
        .collect();
    all.chars().filter(|c| !c.is_whitespace()).collect()
}

proptest! {
    #[test]
    fn a_comparison_loses_no_word_of_either_version(
        was in proptest::collection::vec("[aб ]{1,6}|T[ab]{1,2}", 0..6),
        now in proptest::collection::vec("[aб ]{1,6}|T[ab]{1,2}", 0..6),
    ) {
        let source = |parts: &[String]| {
            let one = |p: &String| match p.strip_prefix('T') {
                Some(c) => format!("| h | {c} |\n|---|---|\n| {c} | x |"),
                None => p.trim().to_owned(),
            };
            parts.iter().map(one).collect::<Vec<_>>().join("\n\n")
        };
        let plain = |t: &str| -> String {
            t.replace("|---|---|", "").chars().filter(|c| !c.is_whitespace() && *c != '|').collect()
        };
        let (was, now) = (source(&was), source(&now));
        let chunks = text(&was, &now);
        prop_assert_eq!(letters(&chunks, New), plain(&was));
        prop_assert_eq!(letters(&chunks, Gone), plain(&now));
        for r in places(&was, &now) {
            prop_assert!(!now[r].trim().is_empty());
        }
    }
}
