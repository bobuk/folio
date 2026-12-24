//! A list with blank lines between its items (SPEC §3) is one list: every option and the own
//! line stay in their parts, and a write touches only the lines of what changed.

use folio_core::markdown::{Severity, canonical, parse};
use folio_core::*;
use rstest::rstest;

use super::file::variant;

const LOOSE: &str = "---
folio: 1
---

## Store {#store .decision by=agent x-owner=team}

Where do notes live?

- [ ] a) SQLite {rec}
  - one file

- [ ] b) Files {#o0004 .big note=\"keep me\"}
  - read by hand

- [ ] c) Both

  | Tool | Reads |
  |---|---|
  | git | files |

- own:

- [ ] of the reason
";

fn decision(d: &Document) -> &Decision {
    d.blocks[0].content.decision().unwrap()
}

/// `src` after `op`; it reads back as the new document.
fn write(src: &str, op: impl FnOnce(&Document) -> Op) -> String {
    let p = parse(src);
    let new = apply(&p.doc, op(&p.doc), &Policy::standalone()).unwrap().document;
    let out = p.write(&new).unwrap_or_else(|e| panic!("{e}\n{}", p.print(&new)));
    assert_eq!(canonical(&parse(&out).doc), canonical(&new));
    out
}

fn revise(f: impl FnOnce(&mut Decision)) -> impl FnOnce(&Document) -> Op {
    move |doc| {
        let mut d = decision(doc).clone();
        f(&mut d);
        Op::agent(Kind::Revise {
            block: "store".into(),
            base: doc.blocks[0].content_version(),
            content: Content::Decision(d),
            depends_on: None,
            heading: None,
        })
    }
}

fn ask(part: PartKind, option: Option<usize>, end: usize) -> impl FnOnce(&Document) -> Op {
    move |doc| {
        let range = CharRange { start: 0, end };
        let words = match option {
            Some(i) => PartRange::of_option(decision(doc), part, i, range),
            None => PartRange::new(decision(doc), part, range),
        };
        Op::person(Kind::AskPart {
            thread: None,
            block: "store".into(),
            words: words.unwrap(),
            text: "why?".into(),
            kind: Default::default(),
        })
    }
}

/// The lines `new` has in place of lines of `old`, without the block's heading.
fn changed(old: &str, new: &str) -> Vec<String> {
    similar::TextDiff::from_lines(old, new)
        .iter_all_changes()
        .filter(|c| c.tag() == similar::ChangeTag::Insert)
        .map(|c| c.value().trim_end().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with("## "))
        .collect()
}

#[rstest]
fn blank_lines_between_options_end_no_list(
    #[values(false, true)] crlf: bool,
    #[values(false, true)] bom: bool,
    #[values(false, true)] last_newline: bool,
) {
    let src = variant(LOOSE, crlf, bom, last_newline);
    let p = parse(&src);
    assert_eq!(p.diagnostics, vec![]);
    let d = decision(&p.doc);
    let texts: Vec<&str> = d.options.iter().map(|o| o.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "SQLite\n- one file",
            "Files\n- read by hand",
            "Both\n\n| Tool | Reads |\n|---|---|\n| git | files |",
        ]
    );
    assert_eq!((&d.own, d.reason.as_str()), (&None, "- [ ] of the reason"));
    assert_eq!(p.print(&p.doc), src);

    let out = write(&src, |_| {
        Op::person(Kind::Own {
            block: "store".into(),
            text: "On paper".into(),
            base: None,
        })
    });
    assert_eq!(changed(&src, &out), ["- [x] own: On paper"]);
    let out = write(&src, |_| {
        Op::person(Kind::Pick {
            block: "store".into(),
            option: 2,
            base: None,
        })
    });
    assert_eq!(changed(&src, &out), ["- [x] c) Both"]);

    let out = write(&src, ask(PartKind::OptionText, Some(2), 4));
    let new = changed(&src, &out);
    assert_eq!(new[0], "- [ ] c) Both {#o0005}", "{out}");
    let thread = new.iter().find(|l| l.starts_with("q> {")).unwrap();
    assert!(thread.contains("part=option_text option=o0005"), "{thread}");
    let again = parse(&out);
    assert_eq!(again.diagnostics, vec![]);
    assert_eq!(
        again.doc.blocks[0].resolve(&again.doc.threads[0].anchor),
        Resolution::Resolved { start: 0, end: 4 }
    );
    assert_eq!((out.starts_with('\u{feff}'), out.ends_with('\n')), (bom, last_newline));
    if crlf {
        assert_eq!(out.matches('\n').count(), out.matches("\r\n").count());
    }
    let out = write(&src, ask(PartKind::Reason, None, 5));
    assert!(
        !out.contains("#o0005"),
        "a question on the reason gives no option an id"
    );
}

#[test]
fn the_own_answer_after_a_loose_list_is_read() {
    let src = LOOSE.replace("- own:", "- [x] own: On paper\n\n  and in git");
    let p = parse(&src);
    let d = decision(&p.doc);
    assert_eq!((d.options.len(), d.own.as_deref()), (3, Some("On paper\n\nand in git")));
}

#[rstest]
#[case("- small notes")]
#[case("- small notes\n- old notes")]
#[case("- small notes\n\n- old notes")]
fn plain_bullets_before_the_options_are_the_question(#[case] bullets: &str) {
    let question = format!("Where do notes live?\n\n{bullets}");
    let src = LOOSE.replace("Where do notes live?", &question);
    let p = parse(&src);
    let d = decision(&p.doc);
    assert_eq!((d.options.len(), &d.question), (3, &question));
    let out = write(&src, ask(PartKind::Question, None, 5));
    let new = changed(&src, &out);
    assert_eq!(new.len(), 2, "only the thread is new: {new:?}");
}

/// A thread between two options cuts the body as a blank line does.
#[test]
fn a_thread_between_options_ends_no_list() {
    let src = "---\nfolio: 1\n---\n\n## S {#store .decision}\n\nWhere?\n\n- [ ] a) one\n- [ ] b) two\nq> {#t0001.1}\nq> why?\n- [ ] c) three\n- own:\n\nBecause.\n";
    let p = parse(src);
    let d = decision(&p.doc);
    assert_eq!((d.options.len(), d.reason.as_str()), (3, "Because."));
    assert_eq!(p.print(&p.doc), src);
}

#[test]
fn an_id_two_options_of_a_loose_list_have_is_an_error() {
    let p = parse(&LOOSE.replace("c) Both", "c) Both {#o0004}"));
    let rules: Vec<_> = p.diagnostics.iter().map(|d| (d.line, d.rule, d.severity)).collect();
    assert_eq!(rules, [(15, "option.duplicate", Severity::Error)]);
}

/// With no own line nothing tells such a reason from the options, so the write adds one.
#[rstest]
#[case("- [ ] a) one\n\n- [ ] b) two\n\nBecause.\n", |d: &mut Decision| d.reason = "- [ ] try it".into())]
#[case("- [ ] a) one\n\n- [ ] b) two\n", |d: &mut Decision| d.reason = "- [ ] try it".into())]
#[case("- [ ] a) one\n- [ ] b) two\n\n- [ ] try it\n", |d: &mut Decision| d.options[0].text = "one\n\nmore".into())]
fn a_reason_that_starts_with_a_task_stays_the_reason(#[case] list: &str, #[case] f: fn(&mut Decision)) {
    let src = format!("---\nfolio: 1\n---\n\n## S {{#store .decision}}\n\nWhere?\n\n{list}");
    let out = write(&src, revise(f));
    let p = parse(&out);
    let d = decision(&p.doc);
    assert_eq!((d.options.len(), d.reason.as_str()), (2, "- [ ] try it"), "{out}");
    assert!(out.contains("- own:\n\n- [ ] try it"), "{out}");
}

#[test]
fn options_added_to_and_taken_from_a_loose_list_keep_the_rest() {
    let more = write(
        LOOSE,
        revise(|d| {
            d.options.push(DecisionOption {
                id: None,
                label: "d".into(),
                text: "Paper".into(),
            })
        }),
    );
    let less = write(&more, revise(|d| d.options.truncate(2)));
    for (out, n) in [(more, 4), (less, 2)] {
        let p = parse(&out);
        let d = decision(&p.doc);
        assert_eq!(
            (d.options.len(), d.reason.as_str()),
            (n, "- [ ] of the reason"),
            "{out}"
        );
        assert!(out.contains("b) Files {#o0004 .big note=\"keep me\"}"), "{out}");
    }
}
