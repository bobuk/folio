//! The same document with a host that turns code, diagrams and images on.

use folio_core::Policy;
use folio_ui::MemoryHost;

use super::minimal::document;
use crate::held::*;

#[test]
fn an_enabled_host_has_frames_and_makes_what_they_show() {
    let files = Files::default();
    files.put("images/a.png", png(8, 8, [1, 2, 3]), 1);
    files.put("b.png", png(8, 8, [1, 2, 3]), 1);
    let mut m = MediaWin::over(document(), (900.0, 2400.0), files);
    m.all();
    for key in [
        "media-md-b0-c0-copy",
        "media-md-b1-c0-copy",
        "media-md-b2-c0-open",
        "media-md-b3-c0-why",
        "media-md-b4-p0-open",
        "media-md-b4-p1-why",
        "media-md-b5-d0-copy",
        "media-preamble-c0-copy",
        "media-part-question-x-d-c0-copy",
        "media-part-reason-x-d-c0-open",
    ] {
        assert!(m.w.has(key), "no `{key}` in {:?}", m.keys("media-"));
    }
}

/// Without image files the images stay the words they were; code and diagrams are there.
#[test]
fn a_host_without_files_draws_no_images_and_reads_none() {
    let host = MemoryHost::new(document(), Policy::standalone()).with_code_media();
    let mut m = MediaWin::with(host.clone(), host, (900.0, 2400.0), Default::default());
    m.all();
    assert!(m.w.has("media-md-b2-c0-open"));
    assert!(
        m.keys("media-").iter().all(|k| !k.contains("-p0")),
        "{:?}",
        m.keys("media-")
    );
    assert_eq!(m.files.asked.lock().unwrap().len(), 0);
}

#[test]
fn a_host_that_says_nothing_makes_nothing() {
    let host = MemoryHost::new(document(), Policy::standalone());
    let mut m = MediaWin::with(host.clone(), host, (900.0, 2400.0), Default::default());
    m.rest();
    assert_eq!((m.held.started(), m.keys("media-").len()), (0, 0));
}
