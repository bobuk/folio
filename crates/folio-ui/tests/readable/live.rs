//! A selection lives through what the agent does, and is never a press.

use folio_core::{Author, Kind, Op};
use folio_ui::{Host, MemoryHost};
use rstest::rstest;

use crate::common::*;
use crate::scenes;

fn answer(h: &MemoryHost, thread: u32, text: &str) {
    let text = text.into();
    let to = None;
    let thread = tid(thread);
    h.apply(Op::agent(Kind::Answer { thread, to, text })).unwrap();
}

/// Everything the agent does while the person selects: an answer above, an answer in the same
/// thread, and much more text above.
#[rstest]
#[case::a_block("md-many", "seven cups")]
#[case::a_message("msg-t0004.1", "Add a cup")]
#[case::a_message_that_is_answered("msg-t0003.1", "каком именно")]
fn what_the_agent_says_neither_takes_nor_moves_the_selected_words(
    #[case] part: &str,
    #[case] words: &str,
    #[values(true, false)] folio: bool,
) {
    let h = scenes::lively();
    let mut m = if folio {
        scenes::over(h.clone(), (980.0, 700.0))
    } else {
        // As CM's window: no pictures and none of what comes with them.
        let inner = h.clone();
        let held = crate::held::Files::default();
        crate::held::MediaWin::with(h.clone(), inner, (980.0, 700.0), std::sync::Arc::new(held))
    };
    // The words near the middle of the window, as far as the page goes.
    let down = m.w.drawn(part, words, 0).1[1] - 350.0;
    m.w.wheel(-down.max(0.0));
    m.rest();
    m.w.drag_words(part, words, 0);
    let copied = m.w.rt.selected_text();
    assert_eq!(copied.as_deref(), Some(words));
    let top = m.w.drawn(part, words, 0).1[1];

    answer(&h, 1, "One more answer.\n\nOf two paragraphs.");
    answer(&h, 3, "In the folder of the project.");
    let mut doc = h.document();
    let goal = doc.blocks.iter_mut().find(|b| b.id == "goal").unwrap();
    goal.content = folio_core::Content::Text {
        text: "A new line of the goal.\n\n".repeat(12),
    };
    goal.author = Author::Agent;
    h.set_document(doc);
    // The block above grows for a fifth of a second: the words stand in each frame of it.
    let mut heights = Vec::new();
    for frame in 0..40 {
        m.w.frames(1);
        assert_eq!(m.w.rt.selected_text(), copied, "the selection went away");
        let now = m.w.drawn(part, words, 0).1[1];
        assert!(
            (now - top).abs() < 1.0,
            "frame {frame}: the words moved from {top} to {now}"
        );
        heights.push(m.w.rect("body-goal")[3]);
    }
    let last = heights[39];
    assert!(
        heights[0] < last && heights.is_sorted() && heights[13] == last,
        "{heights:?}"
    );
    m.rest();
    m.w.settle();
    assert!((m.w.drawn(part, words, 0).1[1] - top).abs() < 1.0);
    assert!(m.w.has("selection-bar"));
}

/// In the drawing of a host that knows no parts of a decision.
#[test]
fn a_drag_and_a_double_click_on_an_option_select_and_a_click_chooses() {
    let mut m = scenes::plain();
    let applied = |m: &crate::held::MediaWin| m.w.host.applied().len();
    m.w.drag_words("opt-where-1", "репозиторий", 0);
    assert_eq!(m.w.rt.selected_text().as_deref(), Some("репозиторий"));
    assert_eq!(applied(&m), 0, "a drag chose");
    let at = m.w.middle("opt-where-1", "репозиторий", 0);
    m.w.double_click_at(at);
    assert_eq!(m.w.rt.selected_text().as_deref(), Some("репозиторий"));
    assert_eq!(applied(&m), 0, "a double click chose");
    // The press shows at once: the box leaves the old row while the choice still waits.
    m.w.rt.pointer_down(at.0, at.1);
    m.w.rt.pointer_up(at.0, at.1);
    m.w.frames(4);
    assert_eq!(applied(&m), 0, "chosen before a second click could come");
    let els = m.w.rt.elements();
    let row = els.iter().find(|e| e.key.as_deref() == Some("opt-where-1")).unwrap();
    assert!(row.fill.a > 0.0, "nothing shows the press");
    m.w.settle();
    assert!(matches!(m.w.last_op().unwrap().kind, Kind::Pick { option: 1, .. }));
}

/// With nothing selected the page keeps its place by what the person reads.
#[rstest]
#[case::longer(24)]
#[case::shorter(1)]
fn a_block_above_that_changes_its_height_does_not_move_what_the_person_reads(#[case] lines: usize) {
    let h = scenes::lively();
    let goal = |lines: usize| {
        let mut d = h.document();
        let goal = d.blocks.iter_mut().find(|b| b.id == "goal").unwrap();
        let text = "A line of the goal.\n\n".repeat(lines);
        goal.content = folio_core::Content::Text { text };
        d
    };
    h.set_document(goal(10));
    let mut m = scenes::over(h.clone(), (980.0, 700.0));
    let top = |m: &crate::held::MediaWin| m.w.drawn("md-many", "seven cups", 0).1[1];
    let down = top(&m) - 350.0;
    m.w.wheel(-down);
    m.rest();
    let (before, was) = (top(&m), m.w.rect("body-goal")[3]);
    h.set_document(goal(lines));
    for frame in 0..30 {
        m.w.frames(1);
        let now = top(&m);
        assert!((now - before).abs() < 1.0, "frame {frame}: from {before} to {now}");
    }
    let now = m.w.rect("body-goal")[3];
    assert!((now - was).abs() > 100.0, "{was} to {now}");
}
