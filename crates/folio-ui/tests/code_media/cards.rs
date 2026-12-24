//! Code, diagrams and images where the threads stand beside their words and the window follows what
//! the agent changed, as in folio's file host: a picture has no words, and its cards, its light and
//! its marks are there all the same.

use std::sync::Arc;

use common::beside::{LANE, TIGHT, ask, close};
use folio_core::{BlockChange, ChangeKind, Kind, Passage, Policy, ThreadId};
use folio_ui::{Host, MemoryHost};
use rstest::rstest;

use super::*;

/// The same diagram and the same code twice, with an image between them.
fn source() -> String {
    format!("First words.\n\n{FLOW}\n\n{PICTURE}\n\n{CODE}\n\nMiddle words.\n\n{FLOW}\n\n{CODE}\n\nLast words.")
}

const CODE: &str = "```rust\nlet a = 1;\nlet a = 1;\n```";

fn host(files: &Arc<Files>, src: &str) -> MemoryHost {
    let doc = document(vec![text_block("plan", src), text_block("after", "Other words.")]);
    MemoryHost::new(doc, Policy::standalone())
        .with_decision_parts()
        .with_navigation()
        .with_threads_beside()
        .with_images(files.clone())
}

fn opened(h: &MemoryHost, files: Arc<Files>, size: (f32, f32)) -> MediaWin {
    let mut m = MediaWin::with(h.clone(), h.clone(), size, files);
    m.all();
    m
}

/// A question on `nth` place of `words`, as the window asks it.
fn ask_nth(h: &MemoryHost, words: &str, nth: usize) -> ThreadId {
    let text = h.document().block("plan").unwrap().text();
    let at = text.match_indices(words).nth(nth).unwrap().0;
    let r = folio_core::char_range(&text, at..at + words.len());
    h.apply(folio_core::Op::person(Kind::Ask {
        thread: None,
        block: "plan".into(),
        range: Some(folio_core::CharRange {
            start: r.start,
            end: r.end,
        }),
        text: "Why?".into(),
        kind: folio_core::MessageKind::Question,
    }))
    .unwrap();
    let d = h.document();
    d.threads.iter().max_by_key(|t| t.id.clone()).unwrap().id.clone()
}

/// The key of the `nth` element of the pictures and code named `mark`, whatever piece it is in.
fn item(m: &MediaWin, mark: &str, last: &str, nth: usize) -> String {
    let is = |k: &&String| {
        let of = k.strip_suffix(last).and_then(|k| k.rsplit_once('-'));
        of.is_some_and(|(_, i)| i.starts_with(mark))
    };
    m.keys("media-").iter().filter(is).nth(nth).cloned().expect("no item")
}

fn point(m: &mut MediaWin, [x, y, w, h]: [f32; 4]) {
    m.w.rt.pointer_move(x + w / 2.0, y + h / 2.0);
    m.w.settle();
    m.w.settle();
}

#[test]
fn in_a_wide_page_the_card_of_a_picture_is_at_its_top_and_the_picture_is_not_under_it() {
    let files = Arc::new(files());
    let h = host(&files, &source());
    let (second, image) = (ask_nth(&h, FLOW, 1), ask(&h, "plan", Some(PICTURE)));
    let m = opened(&h, files, LANE);
    for (t, key) in [(&image, "media-md-plan-p0-open"), (&second, "media-md-plan-c2-open")] {
        let ([x, y, ..], [left, top, width, _]) = (m.w.card(t), m.w.rect(key));
        assert!((y - top).abs() < 6.0, "{key} is at {top}, its card at {y}");
        assert!(left + width <= x, "{key} goes under its card");
    }
}

#[test]
fn in_a_narrow_page_the_card_of_a_picture_is_right_after_it() {
    let files = Arc::new(files());
    let h = host(&files, &source());
    let t = ask_nth(&h, FLOW, 0);
    let m = opened(&h, files, TIGHT);
    let of = |key: &str| m.w.rect(key);
    let (first, image) = (item(&m, "c", "-open", 0), item(&m, "p", "-open", 0));
    let ([_, a, _, high], [_, b, _, h2], [_, c, ..]) = (of(&first), m.w.card(&t), of(&image));
    assert!(a + high <= b && b + h2 <= c, "{a} {high} {b} {h2} {c}");
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn between_cards_a_question_is_still_on_the_very_place(#[case] size: (f32, f32)) {
    let src = source();
    let files = Arc::new(files());
    let h = host(&files, &src);
    ask(&h, "plan", Some("First"));
    ask(&h, "plan", Some("Middle"));
    let mut m = opened(&h, files, size);
    let range = |m: &MediaWin| match m.w.last_op().unwrap().kind {
        Kind::Ask { range, .. } => range.map(|r| (r.start, r.end)).unwrap(),
        other => panic!("not an Ask: {other:?}"),
    };
    // The second line of the second code.
    let (path, rect, drawn) = m.w.drawn("md-plan", "let a", 1);
    let i = drawn.rfind("a = 1").unwrap();
    let (from, to) = (m.w.spot(&path, rect, i), m.w.spot(&path, rect, i + 5));
    m.w.drag(from, to);
    m.w.write("Why?");
    m.w.press("ask-send");
    let start = src.rfind("a = 1").unwrap();
    assert_eq!(range(&m), (start, start + 5));
    // The second diagram, and its source.
    let copy = item(&m, "c", "-copy", 2);
    assert_eq!(
        m.copy(&copy),
        FLOW.trim_start_matches("```mermaid\n").trim_end_matches("\n```")
    );
    let key = item(&m, "c", "-ask", 1);
    m.press(&key);
    assert_eq!(m.w.quote().as_deref(), Some(FLOW));
    m.w.type_text("Why?");
    m.w.press("ask-send");
    let start = src.rfind(FLOW).unwrap();
    assert_eq!(range(&m), (start, start + FLOW.len()));
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn the_pointer_on_a_picture_shows_its_cards_and_on_a_card_its_picture(#[case] size: (f32, f32)) {
    let files = Arc::new(files());
    let h = host(&files, &source());
    let (image, other) = (ask(&h, "plan", Some(PICTURE)), ask(&h, "after", Some("Other")));
    let mut m = opened(&h, files, size);
    let key = item(&m, "p", "-open", 0);
    let lit = |m: &MediaWin| [&image, &other].map(|t| m.w.has(&format!("lit-{t}")));
    let clean = m.pixels(&key);
    let at = m.w.rect(&key);
    point(&mut m, at);
    assert_eq!(lit(&m), [true, false]);
    // On the picture it stays so while the pointer moves.
    point(&mut m, [at[0], at[1], at[2] / 2.0, at[3]]);
    assert_eq!(lit(&m), [true, false]);
    let card = m.w.card(&other);
    point(&mut m, card);
    assert_eq!(lit(&m), [false, true]);
    assert!(m.pixels(&key) == clean, "the picture stays lit");
    let card = m.w.card(&image);
    point(&mut m, card);
    assert_eq!(lit(&m), [true, false]);
    assert!(m.pixels(&key) != clean, "nothing shows on the picture");
}

#[test]
fn a_new_card_and_a_closed_one_leave_the_pictures_as_they_are_and_make_none_again() {
    let files = Arc::new(files());
    let h = host(&files, &source());
    let mut m = opened(&h, files, TIGHT);
    let made = m.held.started();
    let t = ask(&h, "plan", Some("Middle"));
    m.frames(3);
    assert!(
        m.keys("media-").iter().all(|k| !k.ends_with("-waits")),
        "a picture went"
    );
    m.all();
    close(&h, &t);
    m.frames(3);
    assert!(
        m.keys("media-").iter().all(|k| !k.ends_with("-waits")),
        "a picture went"
    );
    m.all();
    // Only the file of the image is looked at again, which reads nothing.
    assert_eq!(m.files.reads().len(), 1);
    assert!(m.held.started() - made <= 4, "{} jobs", m.held.started() - made);
}

/// The window over `now` after the agent changed `was`; it is the active one.
fn changed(was: &str, now: &str) -> MediaWin {
    let files = Arc::new(files());
    let h = host(&files, now);
    h.set_changes(
        h.document(),
        vec![BlockChange {
            block: "plan".into(),
            kind: ChangeKind::Changed,
            version: "v1".into(),
            before: Some(Passage::of(&text_block("plan", was))),
            now: Some(Passage::of(&text_block("plan", now))),
            after: None,
            reasons: vec![],
        }],
    );
    let mut m = MediaWin::with(h.clone(), h, SIZE, files);
    m.w.rt.window_focus(true);
    m.all();
    m
}

#[test]
fn a_changed_diagram_has_the_mark_of_its_change_and_no_border_of_a_quote() {
    let old = FLOW.replace("Keep", "Drop");
    let mut m = changed(&format!("Words.\n\n{old}"), &format!("Words.\n\n{FLOW}"));
    let key = "media-md-plan-c0-open";
    let marks: Vec<_> = m
        .keys("changed-")
        .into_iter()
        .filter(|k| k.ends_with("-plan"))
        .collect();
    assert!(!marks.is_empty(), "nothing leads to the change");
    let (mark, picture) = (m.w.rect(&marks[0]), m.w.rect(key));
    assert!((mark[1] - picture[1]).abs() < 2.0, "{mark:?} is not at {picture:?}");
    let shown = m.pixels(key);
    let mut plain = changed(&format!("Words.\n\n{FLOW}"), &format!("Words.\n\n{FLOW}"));
    assert!(shown == plain.pixels(key), "the change is painted as a quote");
}

#[test]
fn a_changed_picture_is_read_when_it_was_on_the_screen_but_not_under_an_open_one() {
    let pass = |m: &mut MediaWin| {
        for _ in 0..15 {
            m.w.rt.frame(0.1);
        }
    };
    let unread = |m: &MediaWin| m.w.host.changes().unwrap().unwrap().len();
    let old = "![A red box](images/old.png)";
    let mut m = changed(old, PICTURE);
    pass(&mut m);
    assert_eq!(unread(&m), 1, "nobody did anything");
    m.press("media-md-plan-p0-open");
    assert!(m.w.has("media-zoom"));
    pass(&mut m);
    assert_eq!(unread(&m), 1, "the open picture covers the page");
    m.w.key(rune::Key::Escape, rune::Mods::default());
    assert!(!m.w.has("media-zoom"));
    pass(&mut m);
    pass(&mut m);
    assert_eq!(unread(&m), 0);
}

#[test]
fn a_quote_in_a_diagram_that_is_not_drawn_has_its_card_at_its_line() {
    let src = "Words.\n\n```mermaid\ngantt\n  title One\n  title Two\n```";
    let files = Arc::new(files());
    let h = host(&files, src);
    let t = ask(&h, "plan", Some("title Two"));
    let m = opened(&h, files, LANE);
    let quote = m.w.rect(&format!("quote-{t}"));
    let y = m.w.card(&t)[1];
    assert!((quote[1] - y).abs() < 6.0, "the card is at {y}, the words at {quote:?}");
    assert!(
        quote[1] > m.w.rect("media-md-plan-c0")[1] + 40.0,
        "it is not on the line"
    );
}
