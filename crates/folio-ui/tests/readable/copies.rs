//! ⌘C puts exactly the words that are read into the clipboard, whatever they are.

use rstest::rstest;
use rune::{Key, Mods};

use crate::common::*;
use crate::held::MediaWin;
use crate::scenes;

/// What the clipboard has after ⌘C.
fn clipboard(m: &mut MediaWin) -> String {
    let mods = Mods {
        cmd: true,
        ..Mods::default()
    };
    m.w.key(Key::Command('c'), mods);
    m.w.rt.take_copy_request().expect("a copy").content().text().to_owned()
}

/// Selects the whole of the first drawn text with `words` inside `part`.
fn take(m: &mut MediaWin, part: &str, words: &str) {
    let (path, _, text) = m.w.drawn(part, words, 0);
    m.w.rt.update(move |_, tx| tx.select_text(path, 0..text.len()));
    m.frames(3);
}

#[rstest]
#[case::title("head", "Черновики", "Черновики отдельным инструментом")]
#[case::tldr("tldr", "folio —", "folio — отдельный инструмент: файл Markdown и окно.")]
#[case::preamble("preamble", "Before", "Before the blocks.")]
#[case::heading("block-many", "All", "All kinds")]
#[case::block("md-many", "First", "First bold words.")]
#[case::question("decision-r1", "Как назвать", "Как назвать инструмент?")]
#[case::option("opt-r1-1", "quill", "quill — перо")]
#[case::own_answer("own-r1", "answer", "My own answer")]
#[case::reason("part-reason-x-r1", "short", "It is short.")]
#[case::code("md-many", "let cups", "let cups = 7;")]
#[case::links("md-many", "See", "See the site and the code.")]
#[case::quote("thread-t0001", "«", "«отдельным инструментом»")]
#[case::person("msg-t0001.1", "почему", "Ты: А почему не внутри CM?")]
#[case::answer("msg-t0001.2", "Так", "Агент: Так им можно пользоваться и вне CM: с любым агентом.")]
#[case::report("report-t0004.1-1", "cup", "Выполнено: The cup is there.")]
#[case::suggestion("diff-s0001", "docs", "рядом с кодом в папке docs/plans")]
#[case::agent_state("live-t0003", "reads", "агент отвечает · reads the notes")]
#[case::version("version-2", "Блок", "Блок написан")]
#[case::comparison("version-view", "Зачёркнутое", "Зачёркнутое уйдёт, выделенное вернётся")]
#[case::standing("waits-r1", "Ждёт", "Ждёт тебя · меняет объём работы")]
fn each_kind_of_text_is_copied_as_it_is_read(#[case] part: &str, #[case] words: &str, #[case] copied: &str) {
    let mut m = scenes::full();
    take(&mut m, part, words);
    assert_eq!(clipboard(&mut m), copied);
}

#[test]
fn an_error_and_the_reason_of_a_change_are_copied() {
    let mut m = scenes::changed();
    m.w.press("reply-t0001");
    m.w.type_text("Why?");
    m.rest();
    let words = [
        ("kept-error", "the disk is full"),
        ("block-store", "The files were too many."),
        ("compare-text-store", "It lived elsewhere."),
    ];
    for (part, words) in words {
        m.w.drag_words(part, words, 0);
        assert_eq!(clipboard(&mut m), words);
    }
}

#[test]
fn a_table_is_copied_as_cells_in_rows() {
    let mut m = scenes::full();
    let from = m.w.ends("md-many", "Name", 0).0;
    let to = m.w.ends("md-many", "seven cups", 0).1;
    m.w.drag(from, to);
    assert_eq!(clipboard(&mut m), "Name\tSize\nkettle\tseven cups");
}

#[test]
fn a_drag_over_blocks_is_copied_in_the_order_of_reading() {
    let mut m = scenes::full();
    let from = m.w.ends("decision-r1", "short", 0).0;
    let to = m.w.ends("md-store", "Markdown", 0).1;
    m.w.drag(from, to);
    let got = clipboard(&mut m);
    assert!(got.starts_with("short."), "{got}");
    assert!(got.ends_with("Документ живёт в файле Markdown"), "{got}");
    assert!(!got.contains("Спросить"), "the name of a button was copied: {got}");
}

/// The caption of an image: its words where the picture is not there.
#[test]
fn the_words_of_an_image_without_its_picture_are_copied() {
    let h = scenes::host();
    let mut doc = h.document();
    doc.blocks.push(text_block("lost", "![A lost box](images/none.png)"));
    h.set_document(doc);
    let mut m = scenes::over(h, (980.0, 4200.0));
    take(&mut m, "md-lost", "A lost box");
    assert_eq!(clipboard(&mut m), "A lost box");
}
