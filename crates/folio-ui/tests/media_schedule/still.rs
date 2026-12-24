//! What is made late does not disturb the person: the text on the page stays, scrolling goes on,
//! the selection and the typed question are there.

use super::*;

const WORDS: &str = "Some words of this part, enough of them for the page to have lines.";
/// A place is lower than its picture.
const IMAGE: &str = "![Tall](tall.png)";

fn concat_words() -> String {
    format!("{WORDS}\n\n{WORDS}\n\n{IMAGE}\n\n{WORDS}")
}

/// Words, with an image in every third block.
fn mixed(n: usize) -> MediaWin {
    let files = Files::default();
    files.put("tall.png", png(300, 420, [9, 120, 9]), 1);
    let blocks = (0..n).map(|i| {
        let words = if i % 3 == 1 { IMAGE } else { WORDS };
        text_block(&format!("b{i}"), words)
    });
    let doc = document(blocks.collect());
    MediaWin::over(doc, PAGE, files)
}

/// The first words on the page, and where they stand.
fn reading(m: &MediaWin) -> (String, f32) {
    let top = m.w.rect("page")[1];
    let els = m.w.rt.elements();
    let words = els.iter().filter(|e| e.path.contains("/md-b"));
    let mut words = words.filter(|e| e.text.as_deref().is_some_and(|t| t.starts_with("Some words")));
    let e = words.find(|e| e.rect[1] + e.rect[3] > top + 1.0).expect("no words");
    (e.path.clone(), e.rect[1])
}

/// The image in a block of its own, and between the paragraphs of a long block; the page stops at
/// different heights of it.
#[rstest::rstest]
#[case::own(&[WORDS, IMAGE, WORDS])]
#[case::inside(&[&concat_words() as &str])]
fn pictures_that_come_above_leave_the_text_where_it_is(#[case] turn: &[&str]) {
    let mut grew = 0;
    for stop in [0.0, 40.0, 80.0, 120.0, 160.0, 200.0] {
        let files = Files::default();
        files.put("tall.png", png(300, 420, [9, 120, 9]), 1);
        let blocks = (0..30).map(|i| text_block(&format!("b{i}"), turn[i % turn.len()]));
        let mut m = MediaWin::over(document(blocks.collect()), PAGE, files);
        for _ in 0..3 {
            m.wheel(-500.0);
        }
        m.wheel(-1.0 - stop);
        m.rest();
        let ((path, was), offset) = (reading(&m), m.offset());
        assert!(m.held.len() > 0);
        m.all();
        let els = m.w.rt.elements();
        let now = els.iter().find(|e| e.path == path).unwrap().rect[1];
        assert!((now - was).abs() < 1.0, "stop {stop}, {path}: {was} then {now}");
        grew += usize::from(m.offset() > offset + 100.0);
    }
    assert!(grew > 0, "no picture above took room");
}

#[test]
fn what_is_made_while_the_page_moves_shows_when_it_stands_still() {
    // The same wheel on two pages, one with nothing made.
    let (mut busy, mut idle) = (gallery(60), gallery(60));
    idle.rest();
    busy.rest();
    for _ in 0..40 {
        busy.wheel(-60.0);
        idle.wheel(-60.0);
        assert_eq!(busy.offset(), idle.offset(), "the page stopped or jumped");
        let (page, had) = (on_page(&busy), shown(&busy));
        assert!(!page.iter().any(|i| had.contains(i)), "a picture came on the way");
        while busy.held.len() > 0 {
            busy.held.go(0);
        }
    }
    busy.rest();
    assert!(!shown(&busy).is_empty());
}

#[test]
fn the_selection_and_the_typed_question_stay() {
    let mut m = mixed(6);
    m.rest();
    let (path, rect, drawn) = m.w.drawn("md-b0", "words", 0);
    let at = drawn.find("words").unwrap();
    let (from, to) = (m.w.spot(&path, rect, at), m.w.spot(&path, rect, at + 5));
    m.w.drag(from, to);
    assert_eq!(m.w.copied().as_deref(), Some("words"));
    m.all();
    assert_eq!(m.w.copied().as_deref(), Some("words"), "the selection went");
    // Now with a question being typed.
    let mut m = mixed(6);
    m.w.press("ask-b0");
    m.w.type_text("Why these");
    m.all();
    assert!(m.w.has("media-md-b1-p0-open"));
    m.w.type_text(" words?");
    let c = m.w.rt.state.composer.as_ref().unwrap();
    assert_eq!((c.block.as_str(), c.edit.text.as_str()), ("b0", "Why these words?"));
}

/// A list of what holds Done never takes the page's room, whatever the questions hold.
#[test]
fn a_question_with_code_is_one_line_among_what_holds_done() {
    let mut m = MediaWin::over(folio_ui::sample::media::document(), PAGE, Files::default());
    m.rest();
    let [_, _, _, footer] = m.w.rect("footer");
    let [_, _, _, page] = m.w.rect("page");
    assert!(footer < 90.0 && page > 500.0, "footer {footer}, page {page}");
}
