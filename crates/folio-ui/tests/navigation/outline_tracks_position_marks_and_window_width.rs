//! The outline: its rows, the place being read, what waits and is new, and how it fits the window.

use folio_core::{Attrs, Author, Block, Content, Document, Policy, Section};
use folio_ui::{LookChoice, Mode, sample};
use rstest::rstest;
use rune::{Key, Mods};

use crate::common::*;

fn block(id: &str, section: Option<Section>, heading: Option<&str>, words: &str) -> Block {
    Block {
        id: id.into(),
        section,
        heading: heading.map(str::to_owned),
        attrs: Attrs::default(),
        author: Author::Agent,
        depends_on: vec![],
        rewrite: false,
        seen: true,
        content: Content::Text { text: words.into() },
    }
}

/// Long blocks: two sections «goal» with a block of no section between them.
fn long() -> Document {
    let words = "Слова этого блока занимают место на странице.\n\n".repeat(12);
    let goal = Some(Section::Goal);
    Document {
        blocks: vec![
            block("a", goal, Some("Первый"), &words),
            block("b", goal, None, &words),
            block("c", None, None, &format!("\n**Начало** слов\nдальше\n\n{words}")),
            block("d", goal, Some("Четвёртый"), &words),
            block("e", None, None, "---"),
            block("f", None, Some("Последний"), "Коротко."),
        ],
        ..Document::default()
    }
}

/// A wide window with the outline open: a new window has it closed.
fn outlined(doc: Document, policy: Policy) -> Win {
    let mut w = navigated(doc, policy, WIDE);
    assert!(!w.has("outline") && w.has("nav-outline"));
    w.press("nav-outline");
    assert!(w.has("outline"));
    w
}

/// The key of the outline's current row.
fn current(w: &Win) -> String {
    let els = w.rt.elements();
    let mark = els.iter().find(|e| e.key.as_deref() == Some("outline-current"));
    let row = mark.expect("no current row").path.strip_suffix("/outline-current");
    els.iter()
        .find(|e| Some(e.path.as_str()) == row)
        .unwrap()
        .key
        .clone()
        .unwrap()
}

/// The rows of the outline from top to bottom.
fn rows(w: &Win) -> Vec<String> {
    let els = w.rt.elements();
    let list = els.iter().find(|e| e.key.as_deref() == Some("outline-list")).unwrap();
    let mut rows: Vec<_> = els
        .iter()
        .filter(|e| e.path.starts_with(&list.path) && e.role == "button")
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.iter().filter_map(|e| e.key.clone()).collect()
}

#[test]
fn the_outline_follows_the_page_and_a_section_that_comes_again_is_its_own_row() {
    let mut w = outlined(long(), Policy::standalone());
    assert_eq!(
        rows(&w),
        [
            "outline-section-section_goal",
            "outline-block-a",
            "outline-block-b",
            "outline-block-c",
            "outline-section-section_goal-d",
            "outline-block-d",
            "outline-block-e",
            "outline-block-f",
        ]
    );
    let first = "Слова этого блока занимают место на странице.";
    for (row, words) in [("a", "Первый"), ("b", first), ("c", "Начало слов"), ("e", "e")] {
        assert_eq!(w.words(&format!("outline-block-{row}")), words);
    }
    w.press("outline-section-section_goal-d");
    assert_eq!(w.focus().as_deref(), Some("section-section_goal-d-title"));
    assert!(w.on_page("section-section_goal-d-title"));
    assert_eq!(current(&w), "outline-section-section_goal-d");
    w.press("outline-section-section_goal");
    assert_eq!(w.focus().as_deref(), Some("section-section_goal-title"));
    assert!(w.on_page("section-section_goal-title"));
}

#[test]
fn the_current_row_follows_jumps_and_the_persons_scrolling() {
    let mut w = outlined(long(), Policy::standalone());
    assert_eq!(current(&w), "outline-section-section_goal");
    // The last block cannot stand at the top of the page: it is still where the person went.
    for id in ["f", "c", "b", "e"] {
        w.press(&format!("outline-block-{id}"));
        assert_eq!(current(&w), format!("outline-block-{id}"));
        assert_eq!(w.focus(), Some(format!("block-{id}")));
        assert!(w.on_page(&format!("block-{id}")), "{id}");
    }
    w.wheel(20_000.0);
    assert_eq!(current(&w), "outline-section-section_goal", "the top of the page");
    w.wheel(-20_000.0);
    assert_eq!(current(&w), "outline-block-f", "the end of the page");
    w.wheel(20_000.0);
    let to_c = w.top("block-c") - w.rect("page")[1];
    w.wheel(-(to_c + 60.0));
    assert_eq!(current(&w), "outline-block-c");
}

#[test]
fn a_row_says_what_waits_and_what_is_new_as_the_page_does() {
    let mut w = outlined(sample::document(), Policy::standalone());
    assert!(w.has("outline-block-r1-waits") && !w.has("outline-block-goal-waits"));
    assert!(w.has("outline-block-goal-new") && w.has("outline-block-store-new"));
    assert!(!w.has("outline-block-r1-new"));
    // Going there and reading on marks nothing.
    w.press("outline-block-goal");
    w.press("outline-block-store");
    w.wheel(-300.0);
    assert!(w.has("mark-goal") && w.has("mark-store") && w.has("outline-block-goal-new"));
    assert!(w.host.applied().is_empty());
    w.press("opt-r1-0");
    w.settle();
    assert!(!w.has("outline-block-r1-waits"));
    w.wheel(20_000.0);
    w.press("seen-all");
    assert!(!w.has("outline-block-goal-new") && !w.has("outline-block-store-new"));
}

#[rstest]
fn the_panels_fit_the_window_and_their_focus_shows(
    #[values(NARROW, WIDE)] size: (f32, f32),
    #[values(13, 20)] points: u32,
    #[values(Mode::Light, Mode::Dark)] mode: Mode,
) {
    let mut w = navigated(sample::cm_draft(), Policy::cm(), size);
    w.rt.update(move |s, _| {
        s.options.look = LookChoice {
            mode: Some(mode),
            size: Some(points),
            ..LookChoice::default()
        }
    });
    w.settle();
    for key in ["nav-outline", "nav-next", "nav-search", "nav-help", "page", "done"] {
        inside(&w, key, size);
    }
    let wide = size == WIDE;
    assert!(!w.has("outline") && !w.has("outline-panel"));
    w.press("nav-outline");
    assert_eq!((w.has("outline"), w.has("outline-panel")), (wide, !wide));
    if wide {
        let [x, _, width, _] = w.rect("outline");
        assert!(x + width <= w.rect("column")[0], "the outline lies over the text");
        let els = w.rt.elements();
        let e = els.iter().find(|e| e.key.as_deref() == Some("outline")).unwrap();
        assert_eq!((e.fill.a, e.border_color), (0.0, None), "the outline has a ground");
    } else {
        inside(&w, "outline-panel", size);
        inside(&w, "outline-close", size);
    }
    assert!(
        w.focus().is_some_and(|k| k.starts_with("outline-section")),
        "{:?}",
        w.focus()
    );
    inside(&w, "outline-list", size);
    // Every row can be reached by Tab, is then in view, and shows its focus.
    let (all, list) = (rows(&w), w.rect("outline-list"));
    let from = all.iter().position(|r| Some(r) == w.focus().as_ref()).unwrap();
    for row in &all[from..] {
        assert_eq!(w.focus().as_ref(), Some(row));
        let [x, y, width, height] = w.rect(row);
        assert!(x >= list[0] && x + width <= list[0] + list[2] + 0.5, "{row}");
        assert!(y >= list[1] - 0.5 && y + height <= list[1] + list[3] + 0.5, "{row}");
        let still = w.rt.capture_subtree_pixels(row).unwrap();
        w.key(Key::Tab, Mods::default());
        let left = w.rt.capture_subtree_pixels(row).unwrap();
        assert!(
            still.size() != left.size() || still.rgba() != left.rgba(),
            "the focus on {row} is not drawn"
        );
    }
    w.cmd(Key::Command('/'));
    inside(&w, "help", size);
    inside(&w, "help-close", size);
    assert_eq!(w.focus().as_deref(), Some("help-close"));
    w.key(Key::Enter, Mods::default());
    assert!(!w.has("help"));
    w.cmd(Key::Command('f'));
    for key in [
        "search-field",
        "search-count",
        "search-prev",
        "search-next",
        "search-close",
    ] {
        if key != "search-count" {
            inside(&w, key, size);
        }
    }
    w.type_text("нет таких слов");
    inside(&w, "search-count", size);
    inside(&w, "search-close", size);
    assert!(w.rect("search-field")[2] > 60.0, "no room to type");
}

#[test]
fn a_choice_in_a_narrow_outline_closes_it_and_escape_gives_the_focus_back() {
    let mut w = navigated(long(), Policy::standalone(), NARROW);
    assert!(!w.has("outline-list"));
    w.press("nav-outline");
    assert!(w.has("outline-panel"));
    w.press("outline-block-b");
    assert!(!w.has("outline-panel"));
    assert_eq!(w.focus().as_deref(), Some("block-b"));
    assert!(w.on_page("block-b"));
    w.shift_cmd('o');
    assert_eq!(w.focus().as_deref(), Some("outline-block-b"), "not at the current row");
    w.key(Key::Tab, Mods::default());
    w.key(Key::Text(" ".into()), Mods::default());
    assert_eq!(w.focus().as_deref(), Some("block-c"), "Space did not choose");
    w.shift_cmd('o');
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("outline-panel"));
    assert_eq!(w.focus().as_deref(), Some("block-c"));
}

#[test]
fn the_outline_beside_the_text_hides_and_comes_back_and_the_page_stays() {
    let mut w = outlined(long(), Policy::standalone());
    w.press("outline-block-c");
    let top = w.top("block-c");
    w.shift_cmd('o');
    assert!(!w.has("outline"));
    assert_eq!(w.focus().as_deref(), Some("block-c"));
    assert!((w.top("block-c") - top).abs() < 200.0, "the page went back to its top");
    w.shift_cmd('o');
    assert_eq!(w.focus().as_deref(), Some("outline-block-c"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("outline"));
    assert_eq!(w.focus().as_deref(), Some("block-c"));
}

fn resize(w: &mut Win, size: (f32, f32)) {
    w.rt.set_viewport(size, 1.0);
    w.settle();
    w.settle();
}

#[test]
fn an_outline_over_the_text_is_closed_for_good_when_the_window_grows_wide() {
    let mut w = navigated(long(), Policy::standalone(), NARROW);
    w.press("nav-outline");
    w.press("outline-block-b");
    w.cmd(Key::Command('f'));
    w.type_text("слова");
    w.shift_cmd('o');
    assert!(w.has("outline-panel") && w.has("search"));
    resize(&mut w, WIDE);
    assert!(!w.has("outline-panel") && !w.has("outline"));
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("search"), "Escape went to an outline that is not drawn");
    resize(&mut w, NARROW);
    assert!(!w.has("outline-panel"), "the outline opened by itself");
}

/// The outline comes from the edge of the window in 180 ms, with the focus in it from the first
/// frame.
fn opens(w: &mut Win, panel: &str) {
    w.tap("nav-outline");
    w.frames(3);
    let ([x, ..], part) = w.rt.presented(panel).unwrap();
    assert!(part > 0.0 && part < 1.0, "{part}");
    assert!(w.focus().is_some_and(|k| k.starts_with("outline-")), "{:?}", w.focus());
    w.frames(9);
    assert_eq!(w.shown(panel), 1.0);
    assert!(w.rect(panel)[0] > x && w.rests());
}

/// At 1140 pt the text leaves a margin for the rows; at any width a closed outline stays closed.
#[test]
fn the_rows_stand_in_the_margin_from_1140_and_no_width_opens_a_closed_outline() {
    let (below, from) = ((1139.0, 700.0), (1140.0, 700.0));
    let mut w = navigated(long(), Policy::standalone(), below);
    let shown = |w: &Win| (w.has("outline"), w.has("outline-panel"));
    let middle = |w: &Win| {
        let [x, _, width, _] = w.rect("column");
        x + width / 2.0
    };
    for size in [from, below, from] {
        resize(&mut w, size);
        assert_eq!(shown(&w), (false, false), "{size:?}");
        assert!(
            (middle(&w) - size.0 / 2.0).abs() <= 1.0,
            "the text is not in the middle"
        );
    }
    let column = w.rect("column");
    opens(&mut w, "outline");
    assert_eq!(w.rect("column"), column, "the text moved with it");
    w.shift_cmd('o');
    w.shift_cmd('o');
    assert_eq!(shown(&w), (true, false));
    assert_eq!(w.rect("column"), column, "the outline moved the text");
    let [x, _, width, _] = w.rect("outline");
    assert!(x >= 0.0 && x + width <= column[0], "the rows do not fit the margin");
    // The one in the margin does not come over the text, and does not come back.
    for size in [below, from] {
        resize(&mut w, size);
        assert_eq!(shown(&w), (false, false), "{size:?}");
    }
    resize(&mut w, below);
    opens(&mut w, "outline-panel");
    assert_eq!(shown(&w), (false, true));
}

/// The way to a block takes 220 ms and its light goes within 320; the wheel takes the page at once.
#[test]
fn the_page_goes_to_a_block_and_the_wheel_takes_it_from_the_way() {
    let offset = |w: &Win| w.rt.scroll_offset_f64("page").unwrap().1;
    let fill_of = |w: &Win, key: &str| {
        let els = w.rt.elements();
        els.iter().find(|e| e.key.as_deref() == Some(key)).unwrap().fill.a
    };
    let fill = |w: &Win| fill_of(w, "block-c");
    let mut w = outlined(long(), Policy::standalone());
    w.tap("outline-block-c");
    w.frames(4);
    let on_way = offset(&w);
    assert_eq!(current(&w), "outline-block-c", "the outline shows the end of the way");
    assert_eq!(w.focus().as_deref(), Some("block-c"));
    assert!(fill(&w) > 0.0);
    w.frames(12);
    let there = offset(&w);
    assert!(on_way > 0.0 && on_way < there, "{on_way} of {there}");
    assert!((w.top("block-c") - w.rect("page")[1] - 12.0).abs() < 1.0);
    w.frames(6);
    assert_eq!((fill(&w), offset(&w)), (0.0, there));
    assert!(w.rests());

    w.tap("outline-block-a");
    w.frames(4);
    let [x, y, width, height] = w.rect("page");
    let before = offset(&w);
    w.rt.wheel(x + width / 2.0, y + height / 2.0, -40.0);
    w.frames(2);
    assert_eq!(fill_of(&w, "block-a"), 0.0, "the light goes with the way");
    w.ms(600);
    let after = offset(&w);
    assert!(
        after > 100.0 && after < there && after >= before - 60.0,
        "{before}, {after}"
    );
    assert_eq!(
        w.focus().as_deref(),
        Some("block-a"),
        "the focus stays where the person went"
    );
}

#[rstest]
#[case::escape(Key::Escape, false)]
#[case::shift_cmd_o(Key::Command('o'), true)]
fn the_focus_from_before_a_narrow_outline_does_not_come_back_in_a_wide_window(#[case] key: Key, #[case] held: bool) {
    let mut w = navigated(long(), Policy::standalone(), NARROW);
    w.press("nav-outline");
    w.press("outline-block-b");
    w.shift_cmd('o');
    assert!(w.has("outline-panel"));
    resize(&mut w, WIDE);
    // Not by a press in the outline: that closes every panel.
    w.rt.update(|_, tx| tx.focus("block-d", true));
    w.settle();
    assert_eq!(w.focus().as_deref(), Some("block-d"));
    let mods = Mods {
        cmd: held,
        shift: held,
        ..Mods::default()
    };
    w.key(key.clone(), mods);
    // ⇧⌘O opens the one in the margin; Escape has nothing to close.
    assert_eq!(w.has("outline"), held);
    if held {
        w.key(key, mods);
    }
    assert_eq!(w.focus().as_deref(), Some("block-d"), "the focus went to an old place");
    resize(&mut w, NARROW);
    assert!(!w.has("outline-panel"), "the outline opened by itself");
}
