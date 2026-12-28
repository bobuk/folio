//! The file format of SPEC §3: what a file reads as, what `folio check` reports, and the
//! lossless property `print(parse(s)) == s` for any input.

use folio_core::markdown::{Severity, canonical, parse, render_new};
use folio_core::*;
use proptest::prelude::*;
use rstest::rstest;

const SPEC_EXAMPLE: &str = "---
folio: 1
title: Черновики отдельным инструментом
state: open
---

## Цель {#goal .goal}

A paragraph about it, with отдельным инструментом.

q> {#t7f2a.1 «отдельным инструментом» ctx=\"about it, with |отдельным инструментом|.\" at=27}
q> а почему не внутри CM?
a> {#t7f2a.2 re=t7f2a.1}
a> Потому что так им можно пользоваться и вне CM.

### р1. Имя {#r1 .decision waits=norec by=person@3fa9a1b2c3d4e5f60718293a4b5c6d7e}

Как назвать инструмент?

- [x] а) folio — лист с пометками
- [ ] б) quill — перо {rec}
- [ ] в) margin — поля
- own:

Мне ближе б), но это вкус.
";

#[test]
fn the_spec_example_reads_as_a_document() {
    let p = parse(SPEC_EXAMPLE);
    assert!(p.folio);
    assert_eq!(p.diagnostics, vec![]);
    insta::assert_json_snapshot!(p.doc);
}

#[test]
fn ids_answers_and_anchors_read_from_id_lines() {
    let p = parse(SPEC_EXAMPLE);
    let t = &p.doc.threads[0];
    assert_eq!(t.id.as_str(), "t7f2a");
    assert_eq!(t.anchor.prefix, "about it, with ");
    assert_eq!(t.anchor.suffix, ".");
    assert_eq!(
        t.messages[1].in_reply_to.as_ref().map(ToString::to_string).as_deref(),
        Some("t7f2a.1")
    );
    assert!(!t.awaits_answer());
    let d = p.doc.block("r1").unwrap().content.decision().unwrap();
    assert_eq!(
        (d.decided_by, d.waits),
        (Author::Person, Some(WaitReason::NoRecommendation))
    );
    assert!(
        d.needs_person(),
        "a confirmation on another question version does not count"
    );
}

#[test]
fn thread_lines_inside_code_and_escaped_ones_are_text() {
    let src = "---\nfolio: 1\n---\n\n## A {#a}\n\n```\nq> code\n```\n\n\\q> literal\n";
    let p = parse(src);
    assert!(p.doc.threads.is_empty());
    assert_eq!(p.doc.block("a").unwrap().text(), "```\nq> code\n```\n\nq> literal");
    assert_eq!(p.print(&p.doc), src);
}

#[test]
fn a_text_line_that_looks_like_a_thread_line_is_escaped_on_write() {
    let p = parse("---\nfolio: 1\n---\n\n## A {#a}\n\nx\n");
    let mut doc = p.doc.clone();
    doc.blocks[0].content = Content::Text {
        text: "q> not a question\n\\a> two slashes".into(),
    };
    let out = p.write(&doc).unwrap();
    assert!(out.contains("\n\\q> not a question\n\\\\a> two slashes\n"), "{out}");
}

#[test]
fn text_that_would_start_a_block_is_refused() {
    let p = parse("---\nfolio: 1\n---\n\n## A {#a}\n\nx\n");
    let mut doc = p.doc.clone();
    doc.blocks[0].content = Content::Text {
        text: "## B {#b}".into(),
    };
    assert!(p.write(&doc).unwrap_err().to_string().contains("blocks would read as"));
}

#[test]
fn a_question_typed_without_an_id_line_gets_one_at_the_next_write() {
    let src = "---\nfolio: 1\n---\n\n## A {#a}\n\ntext\n\nq> why?\n";
    let p = parse(src);
    let t = &p.doc.threads[0];
    assert_eq!(t.messages[0].id.to_string(), "t0001.1");
    assert!(
        p.diagnostics
            .iter()
            .any(|d| d.rule == "message.no_id" && d.severity == Severity::Warning)
    );
    let answered = apply(
        &p.doc,
        Op::agent(Kind::Answer {
            thread: t.id.clone(),
            to: Some(t.messages[0].id.clone()),
            text: "because".into(),
        }),
        &Policy::standalone(),
    )
    .unwrap()
    .document;
    let out = p.write(&answered).unwrap();
    assert!(
        out.ends_with("q> {#t0001.1}\nq> why?\na> {#t0001.2 re=t0001.1}\na> because\n"),
        "{out}"
    );
}

#[rstest]
#[case("## A {#a}\n\nx\n\n## A {#a}\n", "block.duplicate")]
#[case("## D {#d .decision waits=later}\n\n- [ ] a) x\n- [ ] b) y\n", "attr.waits")]
#[case("## D {#d .decision}\n\n- [x] a) x\n- [x] b) y\n", "decision")]
#[case("## D {#d .decision}\n\n- [ ] a) x\n", "decision")]
#[case("## D {#d .decision}\n\n- [ ] a) x\n- [ ] a) y\n", "decision")]
#[case("## A {#a}\n\nx\n\nq> {#t0001.1}\nq> ?\na> {#t0001.2 re=t0001.5}\na> !\n", "re")]
#[case(
    "## A {#a}\n\nx\n\nq> {#t0001.1}\nq> ?\n\n## B {#b}\n\nq> {#t0001.1}\nq> ?\n",
    "thread.duplicate"
)]
#[case("## A {#a}\n\nx\n\nq> {#t0001.1 «gone»}\nq> ?\n", "anchor.orphaned")]
#[case("## A {#a by=x}\n\nx\n\ns> {#s0001 base=nope}\n", "suggestion.place")]
fn check_finds_each_problem_with_its_line(#[case] body: &str, #[case] rule: &str) {
    let p = parse(&format!("---\nfolio: 1\n---\n\n{body}"));
    let d = p
        .diagnostics
        .iter()
        .find(|d| d.rule == rule)
        .unwrap_or_else(|| panic!("{:?}", p.diagnostics));
    assert!(d.line > 4, "{d:?}");
}

#[test]
fn a_file_without_folio_front_matter_is_not_folio() {
    assert!(!parse("# Plan\n\ntext\n").folio);
    assert!(!parse("---\ntitle: x\n---\n").folio);
    assert!(parse("---\nfolio: 2\n---\n").has_errors());
}

#[test]
fn a_new_file_reads_back_as_its_document() {
    let op = Op::agent(Kind::Write {
        tldr: Tldr {
            decided: "Drafts: files".into(),
            from_you: Some("a name".into()),
            risk: None,
        },
        blocks: vec![
            NewBlock {
                id: "goal".into(),
                section: Some(Section::Goal),
                heading: None,
                attrs: Attrs::default(),
                depends_on: vec![],
                content: Content::Text {
                    text: "Keep Drafts.".into(),
                },
            },
            NewBlock {
                id: "store".into(),
                section: Some(Section::What),
                heading: Some("Store".into()),
                attrs: Attrs::default(),
                depends_on: vec![],
                content: Content::Decision(Decision {
                    question: "Where?".into(),
                    options: vec![
                        DecisionOption {
                            id: None,
                            label: "SQLite".into(),
                            text: "In the Board database.".into(),
                        },
                        DecisionOption {
                            id: None,
                            label: "b".into(),
                            text: "In files.".into(),
                        },
                    ],
                    chosen: Some(0),
                    own: None,
                    recommended: Some(0),
                    reason: "one store".into(),
                    decided_by: Author::Agent,
                    confirmed_at: None,
                    waits: Some(WaitReason::Scope),
                    product: true,
                }),
            },
        ],
    });
    let mut doc = apply(&Document::default(), op, &Policy::standalone()).unwrap().document;
    doc.meta.title = Some("Drafts".into());
    let text = render_new(&doc);
    insta::assert_snapshot!(text);
    let back = parse(&text);
    assert!(!back.has_errors(), "{:?}", back.diagnostics);
    assert_eq!(canonical(&back.doc), canonical(&doc));
}

/// The decision an agent proposed an option for, in a file with other text around it.
const PROPOSED: &str = "---
folio: 1
---

## Store {#store .decision by=agent}

Where do notes live?

- [x] a) SQLite {rec}
- [ ] b) Files
- own:

One store.

## Steps {#steps depends_on=store}

1. Make a table.
";

fn person(src: &str, kind: Kind) -> String {
    let p = parse(src);
    let new = apply(&p.doc, Op::person(kind), &Policy::standalone()).unwrap().document;
    p.write(&new).unwrap()
}

fn own(text: &str) -> Kind {
    Kind::Own {
        block: "store".into(),
        text: text.into(),
        base: None,
    }
}

fn pick(option: usize) -> Kind {
    Kind::Pick {
        block: "store".into(),
        option,
        base: None,
    }
}

/// The list as the file has it: one `[x]`, and the recommendation where it was.
fn list(src: &str) -> Vec<&str> {
    let list: Vec<&str> = src.lines().filter(|l| l.starts_with("- ")).collect();
    assert_eq!(src.matches("[x]").count(), 1, "{src}");
    assert!(list[0].ends_with("a) SQLite {rec}"), "{src}");
    list
}

#[test]
fn a_choice_moves_from_the_agents_option_to_an_own_answer_and_back() {
    let mut src = PROPOSED.to_string();
    let steps = [
        (
            own("In git."),
            ["- [ ] a) SQLite {rec}", "- [ ] b) Files", "- [x] own: In git."],
            "In git.",
        ),
        (
            own("In mail."),
            ["- [ ] a) SQLite {rec}", "- [ ] b) Files", "- [x] own: In mail."],
            "In mail.",
        ),
        (pick(0), ["- [x] a) SQLite {rec}", "- [ ] b) Files", "- own:"], "SQLite"),
        (
            own("On paper."),
            ["- [ ] a) SQLite {rec}", "- [ ] b) Files", "- [x] own: On paper."],
            "On paper.",
        ),
        (pick(1), ["- [ ] a) SQLite {rec}", "- [x] b) Files", "- own:"], "Files"),
    ];
    for (kind, want, answer) in steps {
        src = person(&src, kind);
        assert_eq!(list(&src), want);
        let p = parse(&src);
        assert_eq!(p.diagnostics, vec![]);
        assert_eq!(p.doc.outcome().decisions[0].answer, answer);
        assert!(p.doc.block("store").unwrap().content.decision().unwrap().confirmed());
        assert_eq!(p.print(&p.doc), src);
    }
}

/// folio 0.1.0 left `[x]` at the option an own answer replaced.
#[test]
fn a_file_with_two_marks_reads_with_the_own_answer_and_loses_the_old_mark_at_the_next_choice() {
    let legacy = PROPOSED.replace("- own:", "- [x] own: In git.");
    let p = parse(&legacy);
    assert_eq!(p.diagnostics, vec![]);
    let d = p.doc.block("store").unwrap().content.decision().unwrap();
    assert_eq!(
        (d.own.as_deref(), d.chosen, d.recommended),
        (Some("In git."), None, Some(0))
    );
    assert_eq!(p.doc.outcome().decisions[0].choice, result::Choice::Own);
    assert_eq!(p.print(&p.doc), legacy, "reading changes nothing");

    let asked = Kind::Ask {
        thread: None,
        block: "steps".into(),
        range: None,
        text: "why?".into(),
        kind: MessageKind::Question,
    };
    let other = person(&legacy, asked);
    assert!(
        other.contains("- [x] a) SQLite {rec}"),
        "a line of another change moved: {other}"
    );

    assert_eq!(list(&person(&legacy, own("In mail.")))[2], "- [x] own: In mail.");
    assert_eq!(list(&person(&legacy, pick(0)))[0], "- [x] a) SQLite {rec}");
    assert_eq!(list(&person(&legacy, pick(1)))[1], "- [x] b) Files");
}

/// Lines a file is made of, with every feature and every trap.
fn line() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("---".to_string()),
        Just("folio: 1".to_string()),
        Just("# yaml comment".to_string()),
        Just("tldr:".to_string()),
        Just("  decided: x".to_string()),
        Just(String::new()),
        Just("## Цель {#goal .goal .x k=\"v w\"}".to_string()),
        Just("### D {#d .decision waits=norec by=agent}".to_string()),
        Just("## plain heading".to_string()),
        Just("Setext {#s}".to_string()),
        Just("===".to_string()),
        Just("- [x] a) one {rec}".to_string()),
        Just("- [ ] b) two".to_string()),
        Just("- own: mine".to_string()),
        Just("  continued".to_string()),
        Just("q> {#t0001.1 «слово» ctx=\"a|слово|b\" at=3 closed}".to_string()),
        Just("q> {#t0002.1}".to_string()),
        Just("a> {#t0001.2 re=t0001.1}".to_string()),
        Just("s> {#s0001 base=12ae32cb1ec02d01eda3581b127c1fee status=proposed}".to_string()),
        Just("s> {#s0001 base=bad}".to_string()),
        Just("q>".to_string()),
        Just("\\q> escaped".to_string()),
        Just("```".to_string()),
        Just("    q> indented code".to_string()),
        Just("<div>".to_string()),
        Just("> quote".to_string()),
        "[a-zа-я {}#.>=«»\"\\\\]{0,16}",
        "q> [a-zа-я {}#.]{0,10}",
        "a> [a-z ]{0,10}",
    ]
}

fn file() -> impl Strategy<Value = String> {
    (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop::collection::vec(line(), 0..24),
    )
        .prop_map(|(bom, crlf, last, lines)| {
            let eol = if crlf { "\r\n" } else { "\n" };
            let mut s = lines.join(eol);
            if last {
                s.push_str(eol);
            }
            if bom {
                s.insert(0, '\u{feff}');
            }
            s
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn printing_what_was_read_gives_the_source_back(s in file()) {
        let p = parse(&s);
        prop_assert_eq!(p.print(&p.doc), s);
    }

    #[test]
    fn a_change_the_file_does_not_hold_leaves_every_byte(s in file()) {
        let p = parse(&s);
        prop_assume!(!p.has_errors() && !p.diagnostics.iter().any(|d| d.rule == "message.no_id"));
        let mut other = p.doc.clone();
        other.revision += 1;
        other.blocks.iter_mut().for_each(|b| b.seen = false);
        prop_assert_eq!(p.print(&other), s);
    }

    #[test]
    fn any_text_reads_and_prints_back(s in "\\PC{0,200}") {
        let p = parse(&s);
        prop_assert_eq!(p.print(&p.doc), s);
    }

    #[test]
    fn a_question_on_any_block_is_written_or_refused_never_lost(s in file(), words in "[a-zа-я ?]{1,12}") {
        let p = parse(&s);
        prop_assume!(!p.has_errors());
        let Some(b) = p.doc.blocks.first() else { return Ok(()) };
        let op = Op::person(Kind::Ask { thread: None, block: b.id.clone(), range: None, text: words, kind: MessageKind::Question });
        let new = apply(&p.doc, op, &Policy::standalone()).unwrap().document;
        if let Ok(out) = p.write(&new) {
            prop_assert_eq!(canonical(&parse(&out).doc), canonical(&new));
        }
    }
}

/// Words of several blocks stand on the id line of their message; a file without them, and
/// attributes folio does not know, stay as they are.
#[test]
fn selected_words_are_written_with_their_message() {
    let words = "отдельным » \"инструментом\"\n\n- [x] а) folio\r\n\ttab \\n";
    let p = parse(SPEC_EXAMPLE);
    let reply = Kind::Reply {
        thread: p.doc.threads[0].id.clone(),
        text: "why both?".into(),
        kind: MessageKind::Question,
    };
    let op = Op::person(Kind::Quoting {
        selected: Selected {
            text: words.into(),
            blocks: vec!["goal".into(), "r1".into()],
            of: Some("t7f2a.2".parse().unwrap()),
        },
        say: Box::new(reply),
    });
    let next = apply(&p.doc, op, &Policy::standalone()).unwrap().document;
    let out = p.print(&next);
    let lines = out.lines().find(|l| l.contains("#t7f2a.3")).unwrap().to_string();
    assert_eq!(
        lines,
        "q> {#t7f2a.3 kind=question selected=\"отдельным » \\\"инструментом\\\"\\n\\n- [x] а) folio\\r\\n\\ttab \\\\n\" \
         blocks=\"goal r1\" of=t7f2a.2}"
    );
    assert_eq!(out.replace(&format!("{lines}\nq> why both?\n"), ""), SPEC_EXAMPLE);
    let back = parse(&out);
    assert_eq!(back.diagnostics, vec![]);
    assert_eq!(back.doc.threads[0].messages[2], next.threads[0].messages[2]);
    let odd = SPEC_EXAMPLE.replace("re=t7f2a.1}", "re=t7f2a.1 selected=\"x\" of=3 mine=1}");
    assert_eq!(parse(&odd).doc.threads[0].messages[1].selected, None);
    assert_eq!(parse(&odd).print(&parse(&odd).doc), odd);
}
