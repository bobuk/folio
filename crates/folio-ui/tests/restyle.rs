//! The look a host gives the page (`Host::restyle`): every value of it arrives where it belongs,
//! and what the host leaves alone stays folio's.

mod common;

use common::*;
use folio_core::Policy;
use folio_ui::{Host, Look, MainButton, MemoryHost, Mode, Page, Spacing, Surface, Texts, Writes, sample};
use rstest::rstest;
use rune::{Color, ElementInfo, TextStyle};

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::srgb_u8(r, g, b)
}

const CHOICE: (u8, u8, u8) = (10, 20, 200);
const HOLDS: (u8, u8, u8) = (200, 100, 10);
const FILL: (u8, u8, u8) = (90, 10, 120);
const INK: (u8, u8, u8) = (250, 240, 230);

fn of(c: (u8, u8, u8)) -> Color {
    rgb(c.0, c.1, c.2)
}

/// A box unlike any other: `n` is in its colours, border, radius and room.
fn surface(n: u8) -> Surface {
    let x = f32::from(n);
    Surface {
        fill: rgb(n, 100, 0),
        border: rgb(n, 0, 100),
        border_widths: [1.0, 1.0, 1.0, x],
        radius: x + 0.5,
        padding: [x + 20.0, x + 10.0],
    }
}

/// A look with no value of folio's own page, and none twice within a kind.
fn second() -> Page {
    let ty = |size: f32| TextStyle::new(size, 400.0).lh(size + 7.0);
    Page {
        text: Texts {
            title: ty(31.0),
            section: ty(27.0),
            block: ty(25.0),
            body: ty(19.0),
            small: ty(16.0),
            small_strong: ty(17.0),
            note: ty(9.0),
            note_strong: ty(10.0),
        },
        space: Spacing {
            column_width: 700.0,
            page: 41.0,
            parts: 29.0,
            head: 21.0,
            blocks: 33.0,
            section: 23.0,
            block: 13.0,
            block_inset: 27.0,
            mark: 5.0,
            lines: 7.0,
            tight: 3.0,
            inline: 11.0,
            apart: 15.0,
            footer: 17.0,
        },
        option: surface(3),
        thread: surface(4),
        folded: surface(5),
        suggestion: surface(6),
        tldr: surface(7),
        choice: of(CHOICE),
        main: Some(MainButton {
            fill: of(FILL),
            ink: of(INK),
        }),
    }
}

fn restyled(doc: folio_core::Document, dark: bool) -> Win {
    let host = MemoryHost::new(doc, Policy::standalone());
    host.set_restyle(|look| Look {
        page: second(),
        holds: of(HOLDS),
        ..look
    });
    let mut w = open(host, None, SIZE);
    w.rt.update(move |s, _| s.options.look.mode = Some(if dark { Mode::Dark } else { Mode::Light }));
    w.settle();
    w
}

fn el(w: &Win, key: &str) -> ElementInfo {
    let found = w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key));
    found.unwrap_or_else(|| panic!("no element `{key}`"))
}

/// The first element inside `key` that shows `words`.
fn words(w: &Win, key: &str, words: &str) -> ElementInfo {
    let root = el(w, key).path;
    let inside = |e: &ElementInfo| e.path == root || e.path.starts_with(&format!("{root}/"));
    let shown = |e: &ElementInfo| e.text_style.is_some() && e.text.as_deref().is_some_and(|t| t.contains(words));
    let found = w.rt.elements().into_iter().find(|e| inside(e) && shown(e));
    found.unwrap_or_else(|| panic!("no `{words}` in `{key}`"))
}

fn size(e: &ElementInfo) -> (f32, f32) {
    let t = e.text_style.as_ref().expect("a text");
    (t.size, t.line_height)
}

fn gap(e: &ElementInfo) -> f32 {
    e.layout.expect("a row or a column").gap[0]
}

fn assert_surface(w: &mut Win, key: &str, want: Surface) {
    let e = el(w, key);
    let [x, y] = want.padding;
    assert_eq!(e.fill, want.fill, "{key}: fill");
    assert_eq!(e.border_color, Some(want.border), "{key}: border");
    assert_eq!(e.radius, want.radius, "{key}: radius");
    assert_eq!(e.inset, [x, y, x, y], "{key}: padding");
    assert_eq!(
        w.left_border(key),
        want.border_widths[3] as usize,
        "{key}: border width"
    );
}

#[rstest]
fn each_text_style_arrives(#[values(false, true)] dark: bool) {
    let w = restyled(sample::document(), dark);
    let doc = w.host.document();
    let title = doc.meta.title.as_deref().unwrap();
    let t = second().text;
    for (what, e, want) in [
        ("title", words(&w, "head", title), t.title),
        ("block title", words(&w, "top-goal", "Цель"), t.block),
        ("body", words(&w, "md-goal", "folio"), t.body),
        ("message", words(&w, "msg-t0001.1", "почему"), t.small),
        ("reply", el(&w, "reply-t0001"), t.small),
        ("question", words(&w, "decision-r1", "Как назвать"), t.small_strong),
        ("option", words(&w, "opt-r1-0", "а"), t.small_strong),
        ("option's words", words(&w, "opt-r1-0", "лист"), t.body),
        ("reason", el(&w, "reason-r1"), t.small),
        ("quote", words(&w, "thread-t0001", "«"), t.note),
        ("diff", el(&w, "diff-s0001"), t.small),
        ("standing", el(&w, "waits-r1"), t.small),
    ] {
        assert_eq!(size(&e), (want.size, want.line_height), "{what}");
    }
    let mut w = restyled(sample::cm_draft(), dark);
    let section = words(&w, "section-section_goal", "");
    assert_eq!(size(&section), (t.section.size, t.section.line_height));
    // A closed thread's line, and the fields of the page.
    w = restyled(sample::document(), dark);
    w.press("close_thread-t0001");
    w.rt.update(|s, tx| {
        s.open_editor("goal", Writes::Text, tx);
        s.ask_block("store", tx);
    });
    w.settle();
    assert_eq!(size(&words(&w, "thread-t0001", "")).0, t.note_strong.size);
    assert_eq!(size(&el(&w, "edit-field")).0, t.body.size);
    assert_eq!(size(&el(&w, "ask-field")).0, t.body.size);
}

#[rstest]
fn each_surface_arrives(#[values(false, true)] dark: bool) {
    let mut w = restyled(sample::document(), dark);
    w.press("seen-all");
    w.press("opt-r1-1");
    w.press("close_thread-t0001");
    let page = second();
    let list = el(&w, "options-r1");
    assert_eq!(
        (list.fill.a, list.border_color),
        (0.0, None),
        "the options have a ground"
    );
    assert_surface(&mut w, "opt-r1-1", page.option);
    assert_surface(&mut w, "thread-t0003", page.thread);
    assert_surface(&mut w, "thread-t0001", page.folded);
    assert_surface(&mut w, "suggestion-s0001", page.suggestion);
    assert_surface(&mut w, "tldr", page.tldr);
    let other = el(&w, "opt-r1-0");
    assert_eq!(
        (other.fill.a, other.border_color),
        (0.0, None),
        "a row not chosen is drawn"
    );
    assert_eq!(other.inset, el(&w, "opt-r1-1").inset, "the rows do not line up");
}

#[test]
fn each_space_arrives() {
    let mut w = restyled(sample::document(), true);
    let s = second().space;
    for (key, want) in [
        ("column", s.parts),
        ("head", s.head),
        ("tldr", s.lines),
        ("doc", s.blocks),
        ("block-goal", s.block),
        ("decision-r1", s.block),
        ("options-r1", s.tight),
        ("footer-actions", s.inline),
        ("thread-t0001", s.lines),
        ("suggestion-s0001", s.block),
        ("opt-r1-0", s.apart),
        ("footer", s.lines),
    ] {
        assert_eq!(gap(&el(&w, key)), want, "{key}");
    }
    let column = el(&w, "column").rect;
    assert_eq!(column[2], s.column_width);
    assert_eq!(
        column[0],
        (SIZE.0 - s.column_width) / 2.0,
        "the text is not in the middle"
    );
    assert_eq!(el(&w, "block-goal").inset[0], s.block_inset);
    assert_eq!(w.left_border("block-goal"), s.mark as usize);
    assert_eq!(el(&w, "footer").inset, [s.page, s.footer, s.page, s.footer]);
    w.press("close_thread-t0001");
    assert_eq!(gap(&el(&w, "thread-t0001")), s.apart);
    let w = restyled(sample::cm_draft(), true);
    assert_eq!(gap(&el(&w, "section-section_goal")), s.section);
}

#[rstest]
fn the_choice_and_the_main_button_have_a_colour_apart_from_what_waits(#[values(false, true)] dark: bool) {
    let mut w = restyled(sample::document(), dark);
    assert_eq!(el(&w, "waits-r1").text_color, Some(of(HOLDS)));
    assert_eq!(el(&w, "rec-r1-0").text_color, Some(of(CHOICE)));
    assert_ne!(
        el(&w, "done").fill,
        of(FILL),
        "Done has its colour while something holds it"
    );
    w.press("opt-r1-1");
    w.settle();
    assert_eq!(el(&w, "done").fill, of(FILL));
    assert_eq!(words(&w, "done", "").text_color, Some(of(INK)));
    // The circle of the chosen option is full.
    let row = format!("{}/", el(&w, "opt-r1-1").path);
    let circle = w.rt.elements().into_iter().find(|e| e.path.starts_with(&row));
    assert_eq!(circle.expect("no circle").fill, of(CHOICE));
    w.rt.update(|s, tx| {
        s.open_editor("goal", Writes::Text, tx);
        s.ask_block("store", tx);
    });
    w.settle();
    for key in ["edit-save", "ask-send"] {
        assert_eq!(el(&w, key).fill, of(FILL), "{key}");
    }
}

#[test]
fn a_host_changes_one_value_and_the_window_follows_it_live() {
    let mut w = window();
    let before = (el(&w, "tldr").fill, size(&words(&w, "md-goal", "folio")));
    w.host.set_restyle(|mut look| {
        look.page.text.title.size = 40.0;
        look
    });
    w.settle();
    let doc = w.host.document();
    assert_eq!(size(&words(&w, "head", doc.meta.title.as_deref().unwrap())).0, 40.0);
    let after = (el(&w, "tldr").fill, size(&words(&w, "md-goal", "folio")));
    assert_eq!(before, after, "what the host left alone changed");
}

/// A host written before `restyle`: only the methods it had to have.
#[test]
fn a_host_that_gives_nothing_new_has_folios_page() {
    struct Old(MemoryHost);
    impl Host for Old {
        fn snapshot(&self) -> folio_ui::Snapshot {
            self.0.snapshot()
        }
        fn apply(&self, op: folio_core::Op) -> Result<folio_core::Changes, folio_core::Error> {
            self.0.apply(op)
        }
        fn watch(&self, notify: folio_ui::Notify) {
            self.0.watch(notify);
        }
    }
    let host = Old(MemoryHost::new(sample::document(), Policy::standalone()));
    let look = Look::new(folio_ui::ThemeId::Cm, true, 13, folio_ui::Lang::En);
    assert_eq!(host.restyle(look).page, Page::of(look.t, look.k));
}
