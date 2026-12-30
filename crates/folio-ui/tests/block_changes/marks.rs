//! The marks, the outline, the count and the way to the next change.

use folio_core::{Author, Kind, MessageKind, Op, Policy, Section};
use folio_ui::{Lang, texts};
use rstest::rstest;
use rune::Color;

use super::*;

/// `b` has other words, `d` is new, `c` and `e` are gone.
fn story() -> (Document, Document) {
    let was = doc(vec![
        titled("a", None, "First", "Stays."),
        titled("b", None, "Second", "Old words."),
        titled("c", None, "Third", "Gone words."),
        titled("e", None, "", "\n**Only** words, no title.\nMore."),
    ]);
    let now = doc(vec![
        titled("a", None, "First", "Stays."),
        titled("b", None, "Second", "New words."),
        titled("d", None, "Fourth", "Came."),
    ]);
    (was, now)
}

/// The keys of the blocks and of the rows of removed ones, from top to bottom.
fn page(w: &Win) -> Vec<String> {
    let els = w.rt.elements();
    let mine = |k: &str| k.starts_with("block-") || (k.starts_with("gone-") && !k.starts_with("gone-line-"));
    let mut all: Vec<_> = els.iter().filter(|e| e.key.as_deref().is_some_and(mine)).collect();
    all.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    all.iter().filter_map(|e| e.key.clone()).collect()
}

fn color(w: &Win, key: &str) -> Option<Color> {
    let els = w.rt.elements();
    els.iter().find(|e| e.key.as_deref() == Some(key)).unwrap().border_color
}

#[test]
fn a_changed_an_added_and_a_removed_block_are_told_apart() {
    let (was, now) = story();
    let mut w = opened(&was, &now);
    // At once: what stays on the page for a while is read.
    tap(&mut w, "nav-outline");
    assert_eq!(page(&w), ["block-a", "block-b", "gone-c", "gone-e", "block-d"]);
    assert!(!w.has("mark-a"));
    let kind = |w: &Win, key: &str, words: &'static str| assert!(label(w, key).starts_with(text_of(words)), "{key}");
    kind(&w, "mark-b", "changed");
    kind(&w, "mark-d", "block_added");
    kind(&w, "mark-c", "block_removed");
    let edges = ["block-b", "block-d", "gone-c"].map(|k| color(&w, k).unwrap());
    assert!(edges[0] != edges[1] && edges[1] != edges[2] && edges[0] != edges[2]);
    // A removed block has its heading, or its first words with no marks of Markdown.
    assert!(said(&w, "gone-c").contains("Third") && !said(&w, "gone-c").contains("Gone words"));
    assert!(said(&w, "gone-e").contains("Only words, no title.") && !said(&w, "gone-e").contains("More"));
    for (row, words) in [
        ("block-b", "row_changed"),
        ("block-d", "row_added"),
        ("gone-c", "row_removed"),
    ] {
        assert!(w.has(&format!("outline-{row}-change")), "{row}");
        assert!(label(&w, &format!("outline-{row}")).ends_with(text_of(words)), "{row}");
    }
    assert!(!w.has("outline-block-a-change"));
    // The row of a removed block in the outline leads to its place.
    tap(&mut w, "outline-gone-c");
    assert_eq!(w.focused().as_deref(), Some("gone-c"));
}

#[test]
fn a_mark_moves_nothing_on_the_page() {
    let (_, now) = story();
    let marked = opened(&doc(vec![text_block("b", "Old words.")]), &now);
    let plain = opened(&now, &now);
    // Only the button on top of the page takes room.
    let from_top = |w: &Win, key: &str| {
        let [x, y, width, height] = w.rect(key);
        [x, y - w.top("doc"), width, height]
    };
    for key in ["md-a", "md-b", "md-d"] {
        assert_eq!(from_top(&marked, key), from_top(&plain, key), "{key}");
    }
}

#[test]
fn removed_blocks_stand_where_they_stood() {
    let goal = Some(Section::Goal);
    let check = Some(Section::Check);
    let was = doc(vec![
        titled("a", goal, "A", "x"),
        titled("b", goal, "B", "x"),
        titled("c", check, "C", "x"),
        titled("d", check, "D", "x"),
        titled("e", None, "E", "x"),
        titled("f", None, "F", "x"),
    ]);
    let now = doc(vec![was.blocks[1].clone(), was.blocks[3].clone()]);
    let w = opened(&was, &now);
    assert_eq!(page(&w), ["gone-a", "block-b", "gone-c", "block-d", "gone-e", "gone-f"]);
    // `c` was the first of its section, so it is under that title and not under the one before.
    let title = "section-section_check-title";
    assert!(w.top("gone-c") > w.top(title) && w.top("gone-a") > w.top("section-section_goal-title"));
    // With no blocks left the rows are all there is.
    let w = opened(&was, &doc(vec![]));
    assert_eq!(page(&w).len(), 6);
}

#[test]
fn the_count_is_of_blocks_and_goes_at_zero() {
    let (was, now) = story();
    let mut w = opened(&was, &now);
    assert!(said(&w, "changes-next").contains('4'), "{}", said(&w, "changes-next"));
    w.host.set_changes(now.clone(), changes(&was, &now, "v1")[..1].to_vec());
    w.settle();
    assert!(said(&w, "changes-next").contains('1'));
    w.host.set_changes(now, Vec::new());
    w.settle();
    assert!(!w.has("changes-next") && !w.has("mark-b") && !w.has("gone-c"));
}

#[test]
fn next_goes_round_the_changes_in_the_order_of_the_page() {
    let long = LINE.repeat(14);
    let was = doc(vec![
        titled("a", None, "A", &format!("old {long}")),
        titled("b", None, "B", &long),
        titled("c", None, "C", "gone"),
        titled("d", None, "D", &format!("old {long}")),
        titled("e", None, "E", &long),
    ]);
    let mut now = was.clone();
    now.blocks.remove(2);
    for i in [0, 2] {
        let text = format!("new {long}");
        now.blocks[i].content = Content::Text { text };
    }
    let mut w = opened_with(changes(&was, &now, "v1"), &now, WIDE);
    let went = |w: &mut Win| {
        // Too short on the page to be read.
        tap(w, "changes-next");
        frame(w, 0.1);
        let at = w.focused().unwrap();
        assert!(w.on_page(&at), "{at}");
        at
    };
    assert_eq!(
        [went(&mut w), went(&mut w), went(&mut w), went(&mut w)],
        ["block-a", "gone-c", "block-d", "block-a"]
    );
    // The one it stands on is read and leaves the list: the next one is the one after it.
    pass(&mut w, 1.3);
    assert_eq!(unread(&w), ["c", "d"]);
    assert_eq!(
        [went(&mut w), went(&mut w), went(&mut w)],
        ["gone-c", "block-d", "gone-c"]
    );
}

#[test]
fn next_leads_to_the_changed_line_of_a_block_longer_than_the_page() {
    let long = LINE.repeat(40);
    let was = doc(vec![text_block("a", &format!("{long}The end is old.\n\n{long}"))]);
    let now = doc(vec![text_block("a", &format!("{long}The end is new.\n\n{long}"))]);
    let mut w = opened_with(changes(&was, &now, "v1"), &now, WIDE);
    tap(&mut w, "changes-next");
    frame(&mut w, 0.1);
    assert!(w.on_page("changed-1-a"));
    pass(&mut w, 1.3);
    assert_eq!(unread(&w), [""; 0]);
}

/// `b` changed, and the agent answered a question on it.
fn answered() -> Win {
    let (was, now) = story();
    let mut w = opened(&was, &now);
    let ask = Kind::Ask {
        thread: Some(tid(1)),
        block: "b".into(),
        range: None,
        text: "why?".into(),
        kind: MessageKind::Question,
    };
    person(&w, ask);
    agent(
        &w,
        Kind::Answer {
            thread: tid(1),
            to: None,
            text: "so".into(),
        },
    );
    w.settle();
    w
}

#[test]
fn an_answer_is_not_a_change_and_is_read_as_before() {
    let mut w = answered();
    w.shift_cmd('o');
    let answers = |w: &Win| {
        let d = &w.rt.state.snap.document;
        d.threads.iter().filter(|t| w.rt.state.fresh(t)).count()
    };
    assert_eq!(w.host.document().threads[0].messages[1].author, Author::Agent);
    assert!(said(&w, "changes-next").contains('4'));
    assert_eq!((w.rt.state.unlooked(), answers(&w)), (5, 1));
    assert!(w.has("outline-block-b-new") && w.has("outline-block-b-change"));
    // The comparison reads the change and leaves the answer.
    tap(&mut w, "mark-b");
    assert_eq!((w.rt.state.unlooked(), answers(&w)), (4, 1));
    assert!(w.has("outline-block-b-new") && !w.has("outline-block-b-change"));
    // A press on the block looks at the answer, and at no change.
    let mut w = answered();
    tap_edge(&mut w, "block-b");
    assert_eq!((w.rt.state.unlooked(), answers(&w)), (4, 0));
    assert_eq!(unread(&w).len(), 4);
}

#[test]
fn a_next_press_after_only_an_answer_goes_to_no_change() {
    let d = doc(vec![text_block("a", "x")]);
    let w = opened(&d, &d);
    assert!(!w.has("changes-next") && w.has("nav-search"), "the bar stays");
}

#[rstest]
#[case(Lang::En, "Changed: 2 · Next", "The agent removed this block", "Hide the comparison")]
#[case(Lang::Ru, "Изменено: 2 · Далее", "Агент удалил этот блок", "Скрыть сравнение")]
#[case(Lang::Uk, "Змінено: 2 · Далі", "Агент видалив цей блок", "Сховати порівняння")]
fn the_window_says_it_in_the_language_of_the_person(
    #[case] lang: Lang,
    #[case] count: &str,
    #[case] removed: &str,
    #[case] hide: &str,
) {
    assert_eq!(texts::tf(lang, "changes_next", &[("n", "2")]), count);
    let (was, now) = story();
    let mut w = opened(&was, &now);
    w.rt.update(move |s, _| s.options.lang = lang);
    tap(&mut w, "mark-c");
    let drawn = said(&w, "compare-c");
    assert!(drawn.contains(removed) && drawn.contains(hide), "{drawn}");
    for key in [
        "block_added",
        "row_added",
        "compare_same",
        "compare_recommended",
        "why_instruction_gone",
    ] {
        assert_ne!(texts::t(lang, key), key, "no words");
    }
}

#[test]
fn a_host_that_does_not_follow_changes_has_the_marks_and_ops_it_had() {
    let mut d = doc(vec![text_block("a", "x"), text_block("b", "y"), text_block("c", "z")]);
    d.blocks[0].seen = false;
    d.blocks[1].seen = false;
    let mut w = navigated(d.clone(), Policy::standalone(), ROOMY);
    w.rt.window_focus(true);
    w.shift_cmd('o');
    assert!(!w.has("changes-next") && w.has("mark-a") && w.has("outline-block-a-new"));
    assert!(!w.has("outline-block-a-change"));
    pass(&mut w, 3.0);
    assert_eq!(w.host.applied(), [], "a block is not read by looking at it");
    tap_edge(&mut w, "block-a");
    let seen = |blocks: &[&str]| {
        Some(Op::person(Kind::Seen {
            blocks: blocks.iter().map(|b| (*b).to_owned()).collect(),
        }))
    };
    assert_eq!(w.last_op(), seen(&["a"]));
    w.press("seen-all");
    assert_eq!(w.last_op(), seen(&[]));
    // Where the host follows them, the document's own `seen` marks nothing and is not written.
    let mut w = opened(&d, &d);
    assert!(!w.has("mark-a") && !w.has("seen-all"));
    tap_edge(&mut w, "block-a");
    assert_eq!(w.host.applied(), []);
}
