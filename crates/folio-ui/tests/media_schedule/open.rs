//! The picture open over the window follows its file and the theme as the one on the page does.

use super::again::{FLOW, mode};
use super::*;
use folio_ui::Mode;

const OPEN: &str = "media-md-image-p0-open";
const RED: [u8; 3] = [200, 0, 0];
const BLUE: [u8; 3] = [0, 0, 200];

/// The page with one image, open over the window.
fn opened() -> MediaWin {
    let files = Files::default();
    files.put("a.png", png(60, 30, RED), 1);
    let doc = document(vec![text_block("image", "![A](a.png)")]);
    let mut m = MediaWin::over(doc, PAGE, files);
    m.all();
    m.press(OPEN);
    m.all();
    assert_eq!(color(&mut m), RED);
    m
}

/// The colour in the middle of the open picture.
fn color(m: &mut MediaWin) -> [u8; 3] {
    let p = m.pixels("media-zoom");
    let solid = p.chunks(4).filter(|c| c[3] == 255);
    let mut of: Vec<[u8; 3]> = solid.map(|c| [c[0], c[1], c[2]]).collect();
    of.sort_unstable();
    of[of.len() / 2]
}

/// So long that the files are looked at again.
fn look_again(m: &mut MediaWin) {
    m.frames(140);
    m.all();
}

fn close(m: &mut MediaWin) {
    m.press("image-preview-close");
    m.frames(60);
    assert!(!m.w.has("media-zoom"));
}

#[test]
fn an_open_picture_changes_with_its_file_and_is_not_read_again_without_that() {
    let mut m = opened();
    let reads = m.files.reads().len();
    (0..3).for_each(|_| look_again(&mut m));
    assert_eq!(m.files.reads().len(), reads, "the file is as it was");
    m.files.put("a.png", png(60, 30, BLUE), 2);
    look_again(&mut m);
    assert_eq!(color(&mut m), BLUE);
    assert_eq!(
        m.files.reads().len(),
        reads + 2,
        "once for the page, once for the window"
    );
}

#[test]
fn a_picture_opened_again_after_its_file_changed_never_shows_the_old_one() {
    let mut m = opened();
    close(&mut m);
    m.files.put("a.png", png(60, 30, BLUE), 2);
    look_again(&mut m);
    m.press(OPEN);
    assert_eq!(color(&mut m), BLUE, "before the large one is made");
    m.all();
    assert_eq!(color(&mut m), BLUE);
}

#[test]
fn an_open_picture_whose_file_is_gone_closes_for_good() {
    let mut m = opened();
    m.files.files.lock().unwrap().clear();
    look_again(&mut m);
    assert!(!m.w.has("media-zoom"));
    assert_eq!(m.w.says("media-md-image-p0-why"), text_of("image_missing"));
    m.files.put("a.png", png(60, 30, RED), 3);
    look_again(&mut m);
    assert!(m.w.has(OPEN) && !m.w.has("media-zoom"));
}

#[test]
fn a_diagram_opened_again_in_another_theme_never_shows_the_old_one() {
    let mut m = MediaWin::over(document(vec![text_block("flow", FLOW)]), PAGE, Files::default());
    let flow = "media-md-flow-c0-open";
    mode(&mut m, Mode::Dark);
    m.all();
    m.press(flow);
    m.all();
    close(&mut m);
    mode(&mut m, Mode::Light);
    m.all();
    m.press(flow);
    let small = m.pixels("media-zoom");
    m.all();
    let light = m.pixels("media-zoom");
    // In a light theme only the letters and the lines are dark, in a dark one the boxes are.
    let ink = |p: &[u8]| p.chunks(4).filter(|c| c[0] < 128).count();
    let (small, light) = (ink(&small), ink(&light));
    assert!(light > 100, "{light}");
    assert!(
        small > light / 2 && small < light * 2,
        "before the large one is made: {small} of {light}"
    );
}
