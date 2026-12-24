//! Parts in the file (SPEC §3): `part=` and `option=` on a thread's id line, `#o0001` in the
//! brace of an option, and what `folio check` says about broken ones.

use folio_core::markdown::{Severity, canonical, parse, resolve_in};
use folio_core::*;
use rstest::rstest;

pub const PLAN: &str = "---
folio: 1
---

## Store {#store .decision by=agent x-owner=team}

Where do notes *live*?

- [x] a) SQLite, **one file** {rec}
* [ ]  b)   Files, `one` a note
- [ ] A long label here {label=\"on paper\"}

q> {#t0001.1 custom=1}
q> Why now?

One file is easy to copy.

## Tail {#tail}

Files stay.
";

pub fn variant(src: &str, crlf: bool, bom: bool, last_newline: bool) -> String {
    let src = if last_newline { src } else { src.trim_end() };
    let src = if crlf {
        src.replace('\n', "\r\n")
    } else {
        src.to_string()
    };
    format!("{}{src}", if bom { "\u{feff}" } else { "" })
}

fn words(doc: &Document, part: PartKind, option: Option<usize>, quote: &str) -> PartRange {
    let d = doc.block("store").unwrap().content.decision().unwrap();
    let whole = CharRange { start: 0, end: 0 };
    let mut r = match option {
        Some(i) => PartRange::of_option(d, part, i, whole),
        None => PartRange::new(d, part, whole),
    }
    .unwrap();
    let at = r.seen.find(quote).unwrap();
    let start = r.seen[..at].chars().count();
    r.range = CharRange {
        start,
        end: start + quote.chars().count(),
    };
    r
}

fn person(src: &str, op: impl FnOnce(&Document) -> Kind) -> String {
    let p = parse(src);
    let new = apply(&p.doc, Op::person(op(&p.doc)), &Policy::standalone())
        .unwrap()
        .document;
    let out = p.write(&new).unwrap_or_else(|e| panic!("{e}\n{}", p.print(&new)));
    let back = parse(&out);
    assert!(!back.has_errors(), "{:?}", back.diagnostics);
    assert_eq!(canonical(&back.doc), canonical(&new));
    out
}

fn ask(part: PartKind, option: Option<usize>, quote: &'static str) -> impl FnOnce(&Document) -> Kind {
    move |doc| Kind::AskPart {
        thread: None,
        block: "store".into(),
        words: words(doc, part, option, quote),
        text: "why?".into(),
        kind: Default::default(),
    }
}

/// The lines of `new` that `old` does not have and the ones it lost.
fn difference(old: &str, new: &str) -> (Vec<String>, Vec<String>) {
    let diff = similar::TextDiff::from_lines(old, new);
    let of = |tag| {
        diff.iter_all_changes()
            .filter(|c| c.tag() == tag)
            .map(|c| c.value().trim_end_matches(['\r', '\n']).to_string())
            .filter(|l| !l.is_empty())
            .collect()
    };
    (of(similar::ChangeTag::Delete), of(similar::ChangeTag::Insert))
}

#[rstest]
#[case((PartKind::Question, None), "*live*", None, "part=question")]
#[case((PartKind::Reason, None), "easy", None, "part=reason")]
#[case(
    (PartKind::OptionText, Some(0)), "one file",
    Some(("- [x] a) SQLite, **one file** {rec}", "- [x] a) SQLite, **one file** {rec #o0001}")),
    "part=option_text option=o0001"
)]
#[case(
    (PartKind::OptionLabel, Some(1)), "b",
    Some(("* [ ]  b)   Files, `one` a note", "* [ ]  b)   Files, `one` a note {#o0001}")),
    "part=option_label option=o0001"
)]
#[case(
    (PartKind::OptionLabel, Some(2)), "paper",
    Some((
        "- [ ] A long label here {label=\"on paper\"}",
        "- [ ] A long label here {label=\"on paper\" #o0001}",
    )),
    "part=option_label option=o0001"
)]
fn a_question_writes_its_thread_and_at_most_the_id_of_its_option(
    #[case] (part, option): (PartKind, Option<usize>),
    #[case] quote: &'static str,
    #[case] line: Option<(&str, &str)>,
    #[case] attrs: &str,
    #[values(false, true)] crlf: bool,
    #[values(false, true)] bom: bool,
    #[values(false, true)] last_newline: bool,
) {
    let src = variant(PLAN, crlf, bom, last_newline);
    let out = person(&src, ask(part, option, quote));
    let (gone, new) = difference(&src, &out);
    assert_eq!(gone, line.map(|l| l.0.to_string()).into_iter().collect::<Vec<_>>());
    let mut new = new.into_iter();
    if let Some((_, now)) = line {
        assert_eq!(new.next().as_deref(), Some(now));
    }
    let id_line = new.next().unwrap();
    assert!(id_line.starts_with(&format!("q> {{#t0002.1 «{quote}»")), "{id_line}");
    assert!(id_line.ends_with(&format!("{attrs} kind=question}}")), "{id_line}");
    assert_eq!(new.collect::<Vec<_>>(), ["q> why?"]);
    if crlf {
        assert_eq!(out.matches('\n').count(), out.matches("\r\n").count());
    }
    assert_eq!((out.starts_with('\u{feff}'), out.ends_with('\n')), (bom, last_newline));
}

#[test]
fn a_choice_writes_a_box_and_leaves_ids_and_unknown_attributes() {
    let src = PLAN.replace("one` a note", "one` a note {#o0004 .big note=\"keep me\"}");
    let picked = Kind::Pick {
        block: "store".into(),
        option: 1,
        base: None,
    };
    let (_, new) = difference(&src, &person(&src, |_| picked));
    assert_eq!(
        &new[1..],
        [
            "- [ ] a) SQLite, **one file** {rec}",
            "* [x]  b)   Files, `one` a note {#o0004 .big note=\"keep me\"}",
        ]
    );
}

#[test]
fn options_written_in_another_order_keep_their_attributes() {
    let src = PLAN.replace("one` a note", "one` a note {#o0004 .big}");
    let p = parse(&src);
    let changed = |f: &dyn Fn(&mut Decision)| {
        let mut doc = p.doc.clone();
        let Content::Decision(d) = &mut doc.blocks[0].content else {
            panic!("a decision")
        };
        f(d);
        p.write(&doc).unwrap()
    };
    let out = changed(&|d| {
        d.options.swap(0, 1);
        (d.chosen, d.recommended) = (Some(1), Some(1));
    });
    assert!(
        out.contains("- [ ] b) Files, `one` a note {#o0004 .big}\n- [x] a) SQLite"),
        "{out}"
    );
    let out = changed(&|d| {
        d.options.remove(0);
        (d.chosen, d.recommended) = (None, None);
    });
    assert!(
        out.contains("- [ ] b) Files, `one` a note {#o0004 .big}\n- [ ] A long"),
        "{out}"
    );
    assert!(
        out.contains("\n\nq> {#t0001.1 custom=1}\nq> Why now?\n\nOne file"),
        "{out}"
    );
}

#[test]
fn an_old_file_opens_and_stays_as_it_is() {
    let p = parse(PLAN);
    assert_eq!(p.diagnostics, vec![]);
    let d = p.doc.block("store").unwrap().content.decision().unwrap();
    assert!(d.options.iter().all(|o| o.id.is_none()));
    assert_eq!(p.print(&p.doc), PLAN);
}

const ASKED: &str = "---\nfolio: 1\n---\n\n## S {#s .decision}\n\nWhere?\n\n- [ ] a) one file {#o0001}\n- [ ] b) two files {#o0002}\n- own:\n\n";

#[rstest]
#[case("«file» part=option_text option=o0001", None)]
#[case("«file» part=option_text option=o0003", Some(("anchor.orphaned", Severity::Warning)))]
#[case("«file» part=reason", Some(("anchor.orphaned", Severity::Warning)))]
#[case("«file» part=own", Some(("anchor.orphaned", Severity::Warning)))]
#[case("«file» part=option_text", Some(("anchor.part", Severity::Error)))]
#[case("«file» option=o0001", Some(("anchor.part", Severity::Error)))]
#[case("«file» part=question option=o0001", Some(("anchor.part", Severity::Error)))]
#[case("«file» part=text option=o0001", Some(("anchor.part", Severity::Error)))]
#[case("«file» part=option_text option=first", Some(("anchor.part", Severity::Error)))]
#[case("part=question", Some(("anchor.part", Severity::Error)))]
fn check_names_broken_part_metadata(#[case] attrs: &str, #[case] want: Option<(&str, Severity)>) {
    let src = format!("{ASKED}q> {{#t0001.1 {attrs}}}\nq> why?\n");
    let p = parse(&src);
    let got: Vec<_> = p.diagnostics.iter().map(|d| (d.rule, d.severity)).collect();
    assert_eq!(got, want.into_iter().collect::<Vec<_>>(), "{:?}", p.diagnostics);
    assert_eq!(p.print(&p.doc), src);
    let found = resolve_in(&p.doc.blocks[0], &p.doc.threads[0].anchor);
    assert_eq!(
        matches!(found, Resolution::Resolved { .. }),
        want.is_none(),
        "{found:?}"
    );
}

#[test]
fn check_names_an_id_two_options_have_and_a_thread_on_it_finds_neither() {
    let src = format!(
        "{}q> {{#t0001.1 «file» part=option_text option=o0001}}\nq> why?\n",
        ASKED.replace("#o0002", "#o0001")
    );
    let p = parse(&src);
    let rules: Vec<_> = p.diagnostics.iter().map(|d| (d.line, d.rule, d.severity)).collect();
    assert_eq!(
        rules,
        [
            (10, "option.duplicate", Severity::Error),
            (13, "anchor.ambiguous", Severity::Warning)
        ]
    );
}

#[test]
fn a_brace_that_is_not_the_options_stays_text() {
    let src = ASKED.replace("{#o0001}", "{#note}").replace("{#o0002}", "{rec .big}");
    let p = parse(&src);
    let d = p.doc.blocks[0].content.decision().unwrap();
    assert_eq!(d.options[0].text, "one file {#note}");
    assert_eq!(
        (d.options[1].text.as_str(), d.recommended),
        ("two files {rec .big}", None)
    );
    assert_eq!(p.diagnostics.len(), 1);
    assert_eq!(
        (p.diagnostics[0].rule, p.diagnostics[0].severity),
        ("option.id", Severity::Warning)
    );
}

#[test]
fn a_quote_is_found_as_drawn_in_its_part_only() {
    let src = ASKED
        .replace("one file", "one **big** file")
        .replace("two files", "one big file");
    let src = format!("{src}q> {{#t0001.1 «one big file» part=option_text option=o0001}}\nq> why?\n");
    let p = parse(&src);
    let (b, a) = (&p.doc.blocks[0], &p.doc.threads[0].anchor);
    assert_eq!(resolve_in(b, a), Resolution::Resolved { start: 0, end: 16 });
}
