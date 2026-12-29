//! The right button: a comment and a copy on selected words, and the ways of a link.

use folio_core::Kind;
use rune::Key;

use crate::common::*;
use crate::held::MediaWin;
use crate::scenes;

/// Presses the right button at a point; the titles of the menu that opens.
fn menu(m: &mut MediaWin, at: (f32, f32)) -> Vec<String> {
    m.w.menu_at(at);
    // The menu of a link opens a frame later.
    m.frames(2);
    m.w.menu_titles()
}

fn choose(m: &mut MediaWin, id: &str) {
    m.w.rt.resolve_popup(Some(id)).unwrap();
    m.frames(3);
}

fn copied(m: &mut MediaWin) -> Option<String> {
    m.w.rt.take_copy_request().map(|c| c.content().text().to_owned())
}

#[test]
fn selected_words_are_commented_and_copied_by_the_right_button() {
    let mut m = scenes::full();
    m.w.drag_words("md-goal", "хранит план", 0);
    let at = m.w.middle("md-goal", "хранит план", 0);
    assert_eq!(menu(&mut m, at), [text_of("comment"), text_of("copy")]);
    choose(&mut m, "copy");
    assert_eq!(copied(&mut m).as_deref(), Some("хранит план"));
    assert_eq!(m.w.rt.selected_text().as_deref(), Some("хранит план"));
    menu(&mut m, at);
    choose(&mut m, "comment");
    m.w.type_text("Where?");
    m.w.cmd(Key::Enter);
    let op = m.w.last_op().unwrap();
    assert!(
        matches!(op.kind, Kind::Ask { ref text, .. } if text == "Where?"),
        "{op:?}"
    );
    let doc = m.w.host.document();
    assert_eq!(doc.threads.last().unwrap().anchor.quote, "хранит план");
}

/// The right button on words that are not selected. On macOS it selects them and asks for the menu at
/// once, before the window hears of it; elsewhere it leaves the selection, so they are selected first.
fn menu_on(m: &mut MediaWin, part: &str, words: &str) -> Vec<String> {
    let at = m.w.middle(part, words, 0);
    if !cfg!(target_os = "macos") {
        let (path, _, text) = m.w.drawn(part, words, 0);
        let start = text.find(words).unwrap();
        m.w.rt
            .update(move |_, tx| tx.select_text(path, start..start + words.len()));
        m.frames(1);
    }
    m.w.menu_at(at)
}

/// The page of [`scenes::changed`] with the error of the host on it.
fn with_an_error() -> MediaWin {
    let mut m = scenes::changed();
    m.w.press("reply-t0001");
    m.w.type_text("Why?");
    m.rest();
    m
}

/// The menu is about the words under the pointer, not about the ones selected before.
#[test]
fn the_right_button_offers_a_comment_on_the_words_it_selects() {
    let both = [text_of("comment"), text_of("copy")];
    let mut m = with_an_error();
    // An error is only copied; words of a block after it are commented.
    m.w.drag_words("kept-error", "disk", 0);
    assert!(!m.w.has("selection-comment"));
    assert_eq!(menu_on(&mut m, "md-goal", "хранит"), both);
    // Taken before the window drew anything.
    choose(&mut m, "comment");
    m.w.type_text("Where?");
    assert_eq!(m.w.quote().as_deref(), Some("хранит"));
    m.w.cmd(Key::Enter);
    let doc = m.w.host.document();
    assert_eq!(doc.threads.last().unwrap().anchor.quote, "хранит");
}

/// On one page, for a page takes long to draw: with nothing selected before, and after words of a
/// block that can be commented.
#[test]
fn the_right_button_offers_only_a_copy_where_no_comment_can_be() {
    let mut m = with_an_error();
    let words = [
        ("kept-error", "disk"),
        ("live-t0003", "reads"),
        ("msg-t0001.1", "Ты"),
        ("compare-r1", "Варианты"),
    ];
    for (part, words) in words {
        for after_a_block in [false, true] {
            m.w.rt.update(|_, tx| tx.clear_text_selection());
            m.frames(2);
            if after_a_block {
                m.w.drag_words("md-goal", "хранит план", 0);
                assert!(m.w.has("selection-comment"));
            }
            assert_eq!(
                menu_on(&mut m, part, words),
                [text_of("copy")],
                "{part} {after_a_block}"
            );
            m.w.rt.resolve_popup(None).unwrap();
            m.frames(3);
            assert!(m.w.has("selection-copy") && !m.w.has("selection-comment"));
        }
    }
}

/// CM keeps no unsent words, so a typed question keeps its place.
#[test]
fn the_right_button_offers_no_comment_that_would_close_a_typed_question() {
    let mut m = scenes::plain();
    let blocks: Vec<String> = m.keys("md-");
    m.w.press("ask-where");
    m.w.type_text("Why?");
    let (path, _, text) = m.w.drawn(&blocks[0], "", 0);
    let word = text
        .split_whitespace()
        .find(|w| w.chars().all(char::is_alphabetic))
        .unwrap();
    assert_eq!(menu_on(&mut m, &blocks[0], word), [text_of("copy")], "{path}");
}

#[test]
fn a_link_is_opened_or_its_address_is_copied() {
    let mut m = scenes::full();
    let at = m.w.middle("md-many", "the site", 0);
    assert_eq!(menu(&mut m, at), [text_of("open_link"), text_of("copy_link")]);
    choose(&mut m, "link-copy");
    assert_eq!(copied(&mut m).as_deref(), Some("https://example.com/page"));
    menu(&mut m, at);
    choose(&mut m, "link-open");
    assert_eq!(m.w.rt.take_url_requests(), ["https://example.com/page"]);
}

#[test]
fn a_place_in_a_file_gives_its_path() {
    let mut m = scenes::over(scenes::host(), (980.0, 4200.0));
    let at = m.w.middle("md-many", "the code", 0);
    assert_eq!(menu(&mut m, at), [text_of("open_link"), text_of("copy_path")]);
    choose(&mut m, "link-copy");
    assert_eq!(copied(&mut m).as_deref(), Some("src/main.rs:12"));
}
