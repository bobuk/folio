//! A clean copy (SPEC §9.1): one text for a folio file and for ordinary Markdown, with nothing
//! that only folio reads and everything the person wrote.

use folio_core::markdown::{Include, Notes, Parsed, clean_copy, parse, parse_plain};
use folio_core::*;
use rstest::rstest;

const POLICY: Policy = Policy::standalone();
const FOLIO: &str = include_str!("clean/folio.md");
const PLAIN: &str = include_str!("clean/plain.md");

fn include(options: bool, discussion: bool) -> Include {
    Include { options, discussion }
}

fn folio(body: &str) -> String {
    format!("---\nfolio: 1\n---\n\n{body}")
}

/// The clean copy of a folio file with `body`.
fn clean(body: &str, with: Include) -> String {
    let p = parse(&folio(body));
    assert!(!p.has_errors(), "{:?}", p.diagnostics);
    clean_copy(&p, with)
}

fn act(p: &Parsed, kind: Kind) -> Notes {
    let mut doc = p.doc.clone();
    doc.settle_anchors();
    let by = match kind {
        Kind::Answer { .. } => Author::Agent,
        _ => Author::Person,
    };
    let after = apply(&doc, Op { by, kind }, &POLICY).unwrap().document;
    p.notes(&after).unwrap()
}

/// Ordinary Markdown with two choices, a decision with none and two threads, one of them on
/// words that are gone from `src`.
fn said(src: &str) -> Parsed {
    let before = src.replace("Buy things.", "Buy cheap things.");
    let mut p = parse_plain(&before, &Notes::default());
    let ask = |block: &str, range: Option<(usize, usize)>, text: &str| Kind::Ask {
        thread: None,
        block: block.into(),
        range: range.map(|(start, end)| CharRange { start, end }),
        text: text.into(),
        kind: MessageKind::Question,
    };
    for kind in [
        ask("goal-kept-kept", Some((4, 9)), "How cheap?"),
        ask("fruit", None, "What about plums?"),
        Kind::Answer {
            thread: ThreadId::from_number(2).unwrap(),
            to: None,
            text: "- they are not ripe\n- they are far".into(),
        },
        Kind::CloseThread {
            thread: ThreadId::from_number(1).unwrap(),
        },
    ] {
        p = parse_plain(&before, &act(&p, kind));
    }
    for block in ["fruit", "shop", "when"] {
        let list = p.checklists().into_iter().find(|l| l.block == block).unwrap();
        p = parse_plain(&before, &p.agree(&p.doc, &list).unwrap().0);
    }
    let block = |b: &str| b.to_string();
    let pick = Kind::Pick {
        block: block("fruit"),
        option: 1,
        base: None,
    };
    p = parse_plain(&before, &act(&p, pick));
    let own = Kind::Own {
        block: block("shop"),
        text: "The market.".into(),
        base: None,
    };
    parse_plain(src, &act(&p, own))
}

#[rstest]
#[case::text(false, false, include_str!("clean/folio.clean.md"))]
#[case::options(true, false, include_str!("clean/folio.options.md"))]
#[case::discussion(false, true, include_str!("clean/folio.discussion.md"))]
#[case::both(true, true, include_str!("clean/folio.both.md"))]
fn a_copy_of_a_folio_file_is_what_was_asked_for(#[case] options: bool, #[case] discussion: bool, #[case] want: &str) {
    let p = parse(FOLIO);
    assert!(!p.has_errors(), "{:?}", p.diagnostics);
    let got = clean_copy(&p, include(options, discussion));
    assert_eq!(got, want, "\n{got}");
}

#[rstest]
#[case::text(false, false, include_str!("clean/plain.clean.md"))]
#[case::options(true, false, include_str!("clean/plain.options.md"))]
#[case::discussion(false, true, include_str!("clean/plain.discussion.md"))]
#[case::both(true, true, include_str!("clean/plain.both.md"))]
fn a_copy_of_ordinary_markdown_is_what_was_asked_for(
    #[case] options: bool,
    #[case] discussion: bool,
    #[case] want: &str,
) {
    let got = clean_copy(&said(PLAIN), include(options, discussion));
    assert_eq!(got, want, "\n{got}");
}

#[rstest]
#[case("")]
#[case("\u{feff}# A\r\n\r\nq> x\r\n- [ ] a\r\n- [x] b")]
#[case("---\ntitle: x\nstate: done\n---\n\n\n\n# A {#a .decision}\n\n- own: x\n\n")]
fn ordinary_markdown_with_no_decision_is_copied_byte_for_byte(#[case] src: &str) {
    let p = parse_plain(src, &Notes::default());
    assert_eq!(clean_copy(&p, include(true, true)), src);
}

#[rstest]
#[case::the_front_goes("## A {#a}\n\ntext\n", "## A\n\ntext\n")]
#[case::only_threads_go("## A {#a}\n\none\n\nq> x\na> y\n\ntwo\n", "## A\n\none\n\ntwo\n")]
#[case::words_around_a_thread_stay_apart("## A {#a}\n\none\nq> x\ntwo\n", "## A\n\none\n\ntwo\n")]
#[case::a_thread_at_the_end("## A {#a}\n\none\n\nq> x\n", "## A\n\none\n")]
#[case::no_newline_at_the_end("## A {#a}\n\none\n\nq> x", "## A\n\none")]
#[case::underlined("Title {#a .goal}\n===\n\nx\n", "Title\n===\n\nx\n")]
#[case::ids_in_text("## A {#a}\n\nsee {#a} and `{rec}`\n", "## A\n\nsee {#a} and `{rec}`\n")]
#[case::other_headings("## A {#a}\n\n### B {.x}\n", "## A\n\n### B {.x}\n")]
#[case::escaped(
    "## A {#a}\n\n\\\\q> x\n\n```\n\\q> y\n```\n",
    "## A\n\n\\q> x\n\n```\n\\q> y\n```\n"
)]
#[case::agents_choice(
    "## A {#a .decision by=agent}\n\nQ\n\n- [ ] x\n\n- [x] y\n\n- own:\n",
    "## A\n\nQ\n\n- [x] y\n"
)]
#[case::waits_for_the_person(
    "## A {#a .decision waits=scope by=agent}\n\nQ\n\n- [x] x\n- [ ] y\n",
    "## A\n\nQ\n\n- [ ] x\n- [ ] y\n"
)]
#[case::other_marks_of_an_option(
    "## A {#a .decision}\n\n- [ ] x {#o0001 .mine rec}\n- [ ] y {see}\n",
    "## A\n\n- [ ] x {.mine}\n- [ ] y {see}\n"
)]
fn only_what_folio_reads_goes(#[case] body: &str, #[case] want: &str) {
    assert_eq!(clean(body, Include::default()), want);
}

#[test]
fn the_breaks_and_the_mark_of_the_file_stay() {
    let src = format!(
        "\u{feff}{}",
        folio("## A {#a}\n\none\n\nq> x\n\ntwo\n").replace('\n', "\r\n")
    );
    let p = parse(&src);
    assert_eq!(
        clean_copy(&p, Include::default()),
        "\u{feff}## A\r\n\r\none\r\n\r\ntwo\r\n"
    );
    let talk = clean_copy(&p, include(false, true));
    assert!(
        talk.contains("two\r\n\r\n> **Discussion**\r\n>\r\n> **Person:** x\r\n"),
        "{talk:?}"
    );
    assert_eq!(talk.matches('\n').count(), talk.matches("\r\n").count());
}

#[test]
fn work_and_suggestions_say_what_came_of_them() {
    let src = "## A {#a}\n\nold words\n\n\
        q> {#t0001.1 «old» ctx=\"|old| words\" at=0 kind=instruction state.1=completed report.1=\"Did it.\"}\n\
        q> Do it.\n\
        s> {#s0001 re=t0001.1 base=12ae32cb1ec02d01eda3581b127c1fee status=rejected}\n\
        s> new\n";
    let want = "> **Discussion**\n>\n> > old\n>\n> **Person, instruction, completed:** Do it.\n>\n\
        > **Agent, report, completed:** Did it.\n>\n> **Agent, suggestion, rejected:** new\n";
    let got = clean(src, include(false, true));
    assert!(got.ends_with(want), "{got}");
}

#[test]
fn a_copy_is_ordinary_markdown() {
    for with in [include(false, false), include(true, true)] {
        let copy = clean_copy(&parse(FOLIO), with);
        assert!(!folio_core::markdown::claims_folio(&copy));
        let again = parse_plain(&copy, &Notes::default());
        assert_eq!(clean_copy(&again, with), copy);
    }
}
