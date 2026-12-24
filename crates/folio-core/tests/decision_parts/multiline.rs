//! Parts of many lines (SPEC §3): what is indented under an item is inside it, over nested
//! lists, blank lines, tables and code, and a write keeps the content and the bounds.

use folio_core::markdown::{canonical, parse, render_new};
use folio_core::*;
use proptest::prelude::*;
use rstest::rstest;

use super::file::variant;

const NESTED: &str = "---
folio: 1
---

## Store {#store .decision by=agent}

Where do notes live?

- on a phone
- on a laptop

| Need | Weight |
|---|---|
| offline | high |

- [ ] a) SQLite, one file: {rec}
  - fast search
    - full text
  - [ ] not an option

  It needs a `migration`.
- [x] b)
  | Tool | Reads files |
  |---|---|
  | git | yes |
- [ ] c) Both

  ```sh
  - [ ] cp notes.db

  mv a b
  ```
- own:

Files win when:

- git is there
- [ ] and a person reads them
";

fn decision(d: &Document) -> &Decision {
    d.blocks[0].content.decision().unwrap()
}

#[rstest]
fn nested_lists_blank_lines_tables_and_code_stay_in_their_part(
    #[values(false, true)] crlf: bool,
    #[values(false, true)] bom: bool,
    #[values(false, true)] last_newline: bool,
) {
    let src = variant(NESTED, crlf, bom, last_newline);
    let p = parse(&src);
    assert_eq!(p.diagnostics, vec![]);
    let d = decision(&p.doc);
    assert!(d.question.starts_with("Where do notes live?\n\n- on a phone\n"));
    assert!(d.question.ends_with("| offline | high |"));
    let texts: Vec<&str> = d.options.iter().map(|o| o.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "SQLite, one file:\n- fast search\n  - full text\n- [ ] not an option\n\nIt needs a `migration`.",
            "| Tool | Reads files |\n|---|---|\n| git | yes |",
            "Both\n\n```sh\n- [ ] cp notes.db\n\nmv a b\n```",
        ]
    );
    assert_eq!((d.chosen, d.recommended, &d.own), (Some(1), Some(0), &None));
    assert_eq!(
        d.reason,
        "Files win when:\n\n- git is there\n- [ ] and a person reads them"
    );
    assert_eq!(p.print(&p.doc), src);

    // Another choice and an id change two boxes and a brace; every other line stays.
    let pick = Op::person(Kind::Pick {
        block: "store".into(),
        option: 0,
        base: None,
    });
    let picked = apply(&p.doc, pick, &Policy::standalone()).unwrap().document;
    let ask = Op::person(Kind::AskPart {
        thread: None,
        block: "store".into(),
        words: PartRange::of_option(
            decision(&picked),
            PartKind::OptionText,
            1,
            CharRange { start: 2, end: 6 },
        )
        .unwrap(),
        text: "why?".into(),
        kind: Default::default(),
    });
    let asked = apply(&picked, ask, &Policy::standalone()).unwrap().document;
    let out = p.write(&asked).unwrap();
    let eol = if crlf { "\r\n" } else { "\n" };
    let lines: Vec<(&str, &str)> = src.split(eol).zip(out.split(eol)).filter(|(a, b)| a != b).collect();
    assert_eq!(
        &lines[1..3],
        [
            ("- [ ] a) SQLite, one file: {rec}", "- [x] a) SQLite, one file: {rec}"),
            ("- [x] b)", "- [ ] b) {#o0001}"),
        ],
        "{out}"
    );
    assert!(lines.len() <= 4, "{lines:?}");
}

/// A file with one deeper indent reads as folio 0.1.0 read it.
#[rstest]
#[case("- [ ] a) one\n    more words\n    and more", "one\nmore words\nand more")]
#[case("- [ ] a) one\n  more words", "one\nmore words")]
fn plain_continuation_lines_read_as_before(#[case] item: &str, #[case] want: &str) {
    let src =
        format!("---\nfolio: 1\n---\n\n## S {{#s .decision}}\n\nQ?\n\n{item}\n- [ ] b) two\n- own:\n\nBecause.\n");
    let p = parse(&src);
    assert_eq!(p.diagnostics, vec![]);
    assert_eq!(decision(&p.doc).options[0].text, want);
    assert_eq!(decision(&p.doc).reason, "Because.");
}

fn whole(question: &str, texts: [&str; 2], own: Option<&str>, reason: &str) -> Document {
    let mut d = super::common::decision_content(None);
    d.question = question.into();
    d.reason = reason.into();
    d.own = own.map(str::to_string);
    for (o, text) in d.options.iter_mut().zip(texts) {
        o.text = text.into();
    }
    let mut doc = super::store();
    doc.blocks[0].content = Content::Decision(d);
    doc
}

/// Texts that are hard to tell from the list around them.
#[rstest]
#[case("- one\n- two")]
#[case("one\n    code of four")]
#[case("one\n\n\n- two\n\n  under two")]
#[case("| a | b |\n|---|---|\n| 1 | 2 |")]
#[case("words {rec}")]
#[case("words {#o0009}\nmore")]
#[case("own: not the answer")]
#[case("x) not a label")]
#[case("hard break  \nnext")]
#[case("```\n- [ ] code\n\nq> code\n```")]
#[case("one\nq> not a question")]
#[case("[x] not the box")]
#[case("1. first\n2. second\n\n   more")]
fn any_text_of_a_part_is_written_and_read_back(#[case] text: &str) {
    for (label, rec) in [("a", Some(0)), ("1", None)] {
        let mut doc = whole("Q?", [text, "two"], Some(text), "Because.");
        let Content::Decision(d) = &mut doc.blocks[0].content else {
            panic!("a decision")
        };
        d.options[0].label = label.into();
        d.recommended = rec;
        let src = render_new(&doc);
        let p = parse(&src);
        assert_eq!(decision(&p.doc).options[0].text, text, "{src}");
        assert_eq!(decision(&p.doc).own.as_deref(), Some(text), "{src}");
        assert_eq!(canonical(&p.doc), canonical(&doc), "{src}");
    }
}

#[test]
fn a_question_and_a_reason_that_look_like_threads_are_escaped() {
    let doc = whole("q> is it?", ["one", "two"], None, "a> so\ns> it is");
    let p = parse(&render_new(&doc));
    assert_eq!(canonical(&p.doc), canonical(&doc));
}

fn line() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        "[a-zа-я ]{1,8}",
        "( {0,5})[-*] [a-z]{1,4}",
        " {0,3}- \\[[ x]\\] [a-z]{1,4}",
        "\\| [a-z] \\| [a-z] \\|",
        "[a-z]{1,4} \\{(rec|#o0001|label=x)\\}",
        " {0,4}[0-9]\\. [a-z]{1,4}",
        "(q>|a>|own:) [a-z]{1,4}",
    ]
}

fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(line(), 1..6).prop_map(|l| l.join("\n").trim().to_string())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// What an agent or a person writes into an option or an own answer comes back as it was.
    #[test]
    fn options_and_own_answers_round_trip(a in text(), b in text(), own in prop::option::of(text())) {
        prop_assume!(!a.is_empty() && !b.is_empty());
        let own = own.filter(|o| !o.is_empty());
        let doc = whole("Q?", [&a, &b], own.as_deref(), "Because.");
        let src = render_new(&doc);
        let p = parse(&src);
        prop_assert_eq!(canonical(&p.doc), canonical(&doc), "{}", src);
    }
}
