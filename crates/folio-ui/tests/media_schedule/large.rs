//! A document of a thousand blocks: it shows and scrolls before anything is made, and the work
//! stays within its limits.

use std::thread::current;

use folio_ui::limits::WORK;
use folio_ui::sample::media::{self, FILES, Shows, shows};

use super::*;

fn large() -> MediaWin {
    let files = Files::default();
    (0..FILES).for_each(|n| files.put(&media::image_name(n), media::image(n), 1));
    MediaWin::over(media::document(), PAGE, files)
}

#[test]
fn the_page_shows_and_scrolls_before_anything_is_made() {
    let mut m = large();
    assert!(m.w.says("md-b0").contains("Paragraph 0"));
    // The code is there to read, in one colour.
    assert!(m.w.has("media-md-b3-c0-copy"));
    assert!(m.w.has("media-md-b7-c0-waits") && m.w.has("media-md-b17-p0-waits"));
    let mut at = m.offset();
    for _ in 0..10 {
        m.wheel(-1500.0);
        let now = m.offset();
        assert!(now > at, "the page stopped at {at}");
        at = now;
    }
    assert!(m.offset() > 10_000.0, "{}", m.offset());
    assert_eq!(m.files.reads(), [""; 0], "nothing was read");
    assert_eq!(m.w.rt.state.media_work().kept, 0);
    // Where the person is now there are words and places, no hole.
    let els = m.w.rt.elements();
    let of = |e: &&rune::ElementInfo| e.key.as_deref().is_some_and(|k| k.starts_with("md-b"));
    let seen = |e: &&rune::ElementInfo| e.rect[1] < PAGE.1 && e.rect[1] + e.rect[3] > 0.0;
    assert!(els.iter().filter(of).filter(seen).count() >= 2);
}

#[test]
fn the_work_stays_within_its_limits_and_off_the_windows_thread() {
    let mut m = large();
    let mut most = m.w.rt.state.media_work();
    for step in 0..18 {
        m.wheel(-5000.0);
        while step % 2 == 0 && m.held.len() > 0 {
            m.held.go(0);
        }
        if step == 9 {
            m.rest();
        }
        let now = m.w.rt.state.media_work();
        most.running = most.running.max(now.running);
        most.waiting = most.waiting.max(now.waiting);
        most.kept = most.kept.max(now.kept);
        most.bytes = most.bytes.max(now.bytes);
    }
    assert!(most.running == WORK.running && most.waiting <= WORK.queued, "{most:?}");
    assert!(
        most.kept > 0 && most.kept <= WORK.kept && most.bytes <= WORK.bytes,
        "{most:?}"
    );
    assert!(*m.held.most.lock().unwrap() <= WORK.running);
    let here = current().id();
    assert!(!m.held.threads.lock().unwrap().contains(&here));
    let files = m.files.threads.lock().unwrap();
    assert!(
        !files.is_empty() && !files.contains(&here),
        "a file was read on the window's thread"
    );
}

#[test]
fn what_is_on_the_page_is_made_first_from_its_top() {
    let mut m = gallery(40);
    m.rest();
    let page = on_page(&m);
    assert!(page.len() >= 2, "{page:?}");
    let mut order = Vec::new();
    while m.held.len() > 0 {
        m.held.go(0);
        m.rest();
        order.extend(shown(&m).into_iter().filter(|i| !order.contains(i)).collect::<Vec<_>>());
    }
    assert_eq!(order[..page.len()], page);
    assert!(order.len() > page.len(), "what is a little below is made too");
    assert!(order.len() < 12, "and no more than that: {order:?}");
    assert_eq!(on_page(&m), page);
}

#[test]
fn a_jump_drops_what_waited_and_makes_the_new_page_first() {
    let mut m = gallery(60);
    m.rest();
    let early = m.held.len();
    for _ in 0..12 {
        m.wheel(-700.0);
    }
    m.rest();
    let page = on_page(&m);
    assert!(page[0] > 15, "{page:?}");
    // Those that ran at the time of the jump end first.
    (0..early).for_each(|_| m.held.go(0));
    m.rest();
    let before = m.files.reads().len();
    m.held.go(0);
    m.rest();
    m.held.go(0);
    m.rest();
    let reads = m.files.reads();
    assert_eq!(reads[before..], [name(page[0]), name(page[1])]);
    m.all();
    let near = |i: usize| i < 12 || i > page[0] - 8;
    let odd: Vec<_> = m
        .files
        .reads()
        .into_iter()
        .filter(|r| !(0..60).any(|i| near(i) && name(i) == *r))
        .collect();
    assert_eq!(odd, [""; 0], "images it only passed by were made");
}

#[test]
fn the_sample_has_what_it_says() {
    let count = |f: fn(Shows) -> bool| (0..media::BLOCKS).filter(|&i| f(shows(i))).count();
    assert_eq!(count(|s| matches!(s, Shows::Code(_))), media::CODE);
    assert_eq!(count(|s| matches!(s, Shows::Diagram(_))), media::DIAGRAMS);
    assert_eq!(count(|s| matches!(s, Shows::Image(_))), media::IMAGES);
}

/// With the threads folio really uses; the frames go on until the work is done.
#[test]
fn threads_make_what_the_page_needs() {
    let files = std::sync::Arc::new(Files::default());
    files.put("a.png", png(40, 20, [9, 9, 9]), 1);
    let doc = document(vec![text_block(
        "b0",
        "![A](a.png)\n\n```mermaid\nflowchart TD\n  A --> B\n```",
    )]);
    let host = folio_ui::MemoryHost::new(doc, folio_core::Policy::standalone()).with_images(files.clone());
    let mut w = open(host, None, PAGE);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !(w.has("media-md-b0-p0-open") && w.has("media-md-b0-c0-open")) {
        assert!(std::time::Instant::now() < until, "the work never came");
        w.rt.frame(crate::held::FRAME);
        std::thread::yield_now();
    }
    assert!(!files.threads.lock().unwrap().contains(&current().id()));
}
