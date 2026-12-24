//! SPEC §3: every op rewrites only the lines it owns. Each op runs over the matrix of
//! files (LF or CRLF, with or without a BOM, with or without a final newline; YAML
//! comments, unknown attributes and classes, Unicode in all of them); the bytes outside
//! the op's lines stay, and the file reads back as the op's document.

use folio_core::markdown::{canonical, parse};
use folio_core::*;
use rstest::rstest;

const BASE: &str = "---
folio: 1
# a comment the person keeps
title: Черновики отдельным инструментом
state: open
owner: bobuk
---

Preamble words.

## Цель {#goal .goal .wide note=\"keep me\"}

A paragraph about it, with отдельным инструментом inside.

q> {#t0001.1 «отдельным инструментом» at=27}
q> а почему не внутри CM?

## План {#p1 .what depends_on=r1}

Keep drafts in files.

### р1. Имя {#r1 .decision waits=norec}

Как назвать инструмент?

- [ ] а) folio — лист с пометками {rec}
- [ ] б) quill — перо
- own:

Мне ближе а).

## Tail {#tail}

Last line.
";

fn variant(crlf: bool, bom: bool, final_newline: bool) -> String {
    let mut s = BASE.to_string();
    if !final_newline {
        s.pop();
    }
    if crlf {
        s = s.replace('\n', "\r\n");
    }
    if bom {
        s.insert(0, '\u{feff}');
    }
    s
}

/// The lines from the line holding `from` up to the line holding `to` (or the end).
fn lines(src: &str, from: &str, to: Option<&str>) -> std::ops::Range<usize> {
    let a = src.find(from).unwrap_or_else(|| panic!("{from} not in the file"));
    let a = src[..a].rfind('\n').map_or(0, |i| i + 1);
    let Some(t) = to else { return a..src.len() };
    let b = src[a..].find(t).map(|i| a + i).unwrap();
    let b = src[..b].rfind('\n').map_or(b, |i| i + 1).max(a);
    a..b
}

/// The bytes of `old` whose lines `new` changed (an insertion is an empty range), by a
/// line diff.
fn changed(old: &str, new: &str) -> Vec<std::ops::Range<usize>> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(old.match_indices('\n').map(|(i, _)| i + 1))
        .chain(std::iter::once(old.len()))
        .collect();
    let at = |line: usize| starts[line.min(starts.len() - 1)];
    similar::TextDiff::from_lines(old, new)
        .ops()
        .iter()
        .filter(|op| op.tag() != similar::DiffTag::Equal)
        .map(|op| {
            let r = op.old_range();
            at(r.start)..at(r.end)
        })
        .collect()
}

fn version(doc: &Document, id: &str) -> ContentVersion {
    doc.block(id).unwrap().content_version()
}

fn t1() -> ThreadId {
    ThreadId::from_number(1).unwrap()
}

/// An op and the lines it owns: (from, to) markers in the file.
type Case = (fn(&Document) -> Op, &'static str, Option<&'static str>);

fn answer(_: &Document) -> Op {
    Op::agent(Kind::Answer {
        thread: t1(),
        to: Some(MessageId::new(t1(), 1)),
        text: "Так им можно пользоваться и вне CM.\n\nВторой абзац.".into(),
    })
}

fn ask(_: &Document) -> Op {
    Op::person(Kind::Ask {
        thread: None,
        block: "p1".into(),
        range: Some(CharRange { start: 5, end: 11 }),
        text: "в каких?".into(),
        kind: MessageKind::Question,
    })
}

fn pick(d: &Document) -> Op {
    Op::person(Kind::Pick {
        block: "r1".into(),
        option: 1,
        base: Some(version(d, "r1")),
    })
}

fn own(_: &Document) -> Op {
    Op::person(Kind::Own {
        block: "r1".into(),
        text: "margin".into(),
        base: None,
    })
}

fn revise(d: &Document) -> Op {
    Op::agent(Kind::Revise {
        block: "p1".into(),
        base: version(d, "p1"),
        content: Content::Text {
            text: "Keep drafts in files,\nq> not a thread line.".into(),
        },
        depends_on: None,
        heading: None,
    })
}

fn edit(_: &Document) -> Op {
    Op::person(Kind::Edit {
        block: "tail".into(),
        base: None,
        text: "Последняя строка.".into(),
    })
}

fn add(_: &Document) -> Op {
    Op::agent(Kind::Add {
        after: Some("p1".into()),
        block: NewBlock {
            id: "p2".into(),
            section: None,
            heading: Some("Ещё".into()),
            attrs: Attrs::default(),
            depends_on: vec![],
            content: Content::Text { text: "More.".into() },
        },
    })
}

fn close(_: &Document) -> Op {
    Op::agent(Kind::CloseThread { thread: t1() })
}

fn suggest(d: &Document) -> Op {
    Op::agent(Kind::Suggest {
        thread: t1(),
        id: None,
        to: Some(MessageId::new(t1(), 1)),
        base: version(d, "goal"),
        text: "отдельной программой".into(),
    })
}

fn tldr(_: &Document) -> Op {
    Op::agent(Kind::Tldr {
        tldr: Tldr {
            decided: "Отдельный инструмент: folio".into(),
            from_you: None,
            risk: Some("ещё один бинарь".into()),
        },
    })
}

fn remove(d: &Document, id: &str) -> Op {
    Op::agent(Kind::Remove {
        block: id.into(),
        base: version(d, id),
    })
}

const CASES: [Case; 12] = [
    (answer, "{#t0001.1", Some("## План")),
    (ask, "## План", Some("### р1")),
    (pick, "## План", Some("- own:")),
    (own, "## План", Some("\nМне ближе")),
    (revise, "Keep drafts", Some("### р1")),
    (edit, "## Tail", None),
    (add, "Keep drafts", Some("### р1")),
    (close, "{#t0001.1", Some("q> а почему")),
    (suggest, "{#t0001.1", Some("## План")),
    (tldr, "owner:", Some("---\n")),
    (|d| remove(d, "p1"), "## План", Some("### р1")),
    (|d| remove(d, "tail"), "## Tail", None),
];

#[rstest]
fn every_op_rewrites_only_its_lines(
    #[values(false, true)] crlf: bool,
    #[values(false, true)] bom: bool,
    #[values(false, true)] final_newline: bool,
    #[values(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11)] case: usize,
) {
    let src = variant(crlf, bom, final_newline);
    let parsed = parse(&src);
    assert!(parsed.folio);
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics);
    assert_eq!(parsed.print(&parsed.doc), src, "unchanged prints the source");
    let (op, from, to) = CASES[case];
    let new = apply(&parsed.doc, op(&parsed.doc), &Policy::standalone())
        .unwrap()
        .document;
    let out = parsed.write(&new).unwrap_or_else(|e| panic!("{e}"));
    let to = to.map(|t| {
        if crlf {
            Box::leak(t.replace('\n', "\r\n").into_boxed_str()) as &str
        } else {
            t
        }
    });
    let owned = lines(&src, from, to);
    for c in changed(&src, &out) {
        assert!(
            owned.start <= c.start && c.end <= owned.end,
            "case {case}: changed {c:?} outside {owned:?}\n--- before\n{src}\n--- after\n{out}"
        );
    }
    if crlf {
        assert_eq!(
            out.matches('\n').count(),
            out.matches("\r\n").count(),
            "new lines are CRLF too"
        );
    }
    assert_eq!(out.starts_with('\u{feff}'), bom);
    assert_eq!(canonical(&parse(&out).doc), canonical(&new));
}

#[test]
fn a_block_added_beside_a_removed_one_takes_only_its_place() {
    let parsed = parse(BASE);
    let policy = Policy::standalone();
    let doc = apply(&parsed.doc, add(&parsed.doc), &policy).unwrap().document;
    let doc = apply(&doc, remove(&doc, "p1"), &policy).unwrap().document;
    let out = parsed.write(&doc).unwrap();
    assert_eq!(canonical(&parse(&out).doc), canonical(&doc));
    let owned = lines(BASE, "а почему", Some("### р1"));
    assert!(
        changed(BASE, &out)
            .iter()
            .all(|c| owned.start <= c.start && c.end <= owned.end),
        "{out}"
    );
}

#[test]
fn done_rewrites_only_the_front_matter() {
    let parsed = parse(BASE);
    let mut doc = apply(&parsed.doc, pick(&parsed.doc), &Policy::standalone())
        .unwrap()
        .document;
    doc = apply(&doc, revise(&doc), &Policy::standalone()).unwrap().document;
    let after_pick = parse(&parsed.write(&doc).unwrap());
    let done = apply(
        &after_pick.doc,
        Op::person(Kind::Done { at: 1_766_000_000 }),
        &Policy::standalone(),
    )
    .unwrap()
    .document;
    let out = after_pick.write(&done).unwrap();
    let src = after_pick.source();
    let front = lines(src, "---", Some("\nPreamble"));
    assert!(changed(src, &out).iter().all(|c| c.end <= front.end), "{out}");
    assert!(out.contains("state: done\n"), "{out}");
    assert!(out.contains("done_at: 1766000000\n"), "{out}");
    assert!(out.contains("# a comment the person keeps\n") && out.contains("owner: bobuk\n"));
}

#[test]
fn accepting_a_suggestion_rewrites_its_block_and_thread() {
    let parsed = parse(BASE);
    let s = apply(&parsed.doc, suggest(&parsed.doc), &Policy::standalone())
        .unwrap()
        .document;
    let p = parse(&parsed.write(&s).unwrap());
    let sid = p.doc.threads[0].suggestions[0].id.clone();
    let base = p.doc.threads[0].suggestions[0].base;
    let accepted = apply(
        &p.doc,
        Op::person(Kind::Accept { suggestion: sid, base }),
        &Policy::standalone(),
    )
    .unwrap()
    .document;
    let out = p.write(&accepted).unwrap();
    let owned = lines(p.source(), "## Цель", Some("## План"));
    assert!(
        changed(p.source(), &out)
            .iter()
            .all(|c| owned.start <= c.start && c.end <= owned.end)
    );
    assert!(out.contains("with отдельной программой inside."), "{out}");
    assert!(out.contains("status=accepted"), "{out}");
}
