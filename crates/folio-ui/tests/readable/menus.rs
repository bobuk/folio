//! The right button: a comment and a copy on selected words, and the ways of a link.

use folio_core::Kind;
use rune::{Key, PopupEntry};

use crate::common::*;
use crate::held::MediaWin;
use crate::scenes;

/// Presses the right button at a point; the titles of the menu that opens.
fn menu(m: &mut MediaWin, (x, y): (f32, f32)) -> Vec<String> {
    m.w.rt.pointer_move(x, y);
    m.w.rt.secondary_down(x, y);
    m.w.rt.secondary_up(x, y);
    m.frames(2);
    let Some(shown) = m.w.rt.popup_menu() else {
        return Vec::new();
    };
    let items = shown.entries.iter().filter_map(|e| match e {
        PopupEntry::Item(i) => Some(i.title.clone()),
        _ => None,
    });
    items.collect()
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
