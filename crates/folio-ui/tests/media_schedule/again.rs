//! What is made is kept, and made again only when its source, its file, the theme or the width
//! changed; a result that came too late is not shown.

use folio_core::{Content, Kind, Op};
use folio_ui::{Host, LookChoice, Mode};

use super::*;
use crate::held::Asked;

pub const FLOW: &str = "```mermaid\nflowchart TD\n  A[One] --> B[Two]\n```";

pub fn mode(m: &mut MediaWin, mode: Mode) {
    m.w.rt.update(move |s, _| {
        s.options.look = LookChoice {
            mode: Some(mode),
            ..LookChoice::default()
        }
    });
    m.rest();
}

/// Code, a diagram and an image, a block each.
fn three() -> MediaWin {
    let files = Files::default();
    files.put("a.png", png(60, 30, [200, 0, 0]), 1);
    let blocks = [
        ("code", "```rust\nfn a() {}\n```"),
        ("flow", FLOW),
        ("image", "![A](a.png)"),
    ];
    let blocks = blocks.map(|(id, words)| text_block(id, words)).to_vec();
    let mut m = MediaWin::over(document(blocks), PAGE, files);
    m.all();
    m
}

fn rewrite(m: &mut MediaWin, block: &str, words: &str) {
    let d = m.w.host.document();
    let op = Kind::Revise {
        block: block.into(),
        base: d.block(block).unwrap().content_version(),
        content: Content::Text { text: words.into() },
        depends_on: None,
        heading: None,
    };
    m.w.host.apply(Op::agent(op)).unwrap();
    m.rest();
}

#[test]
fn what_was_made_shows_at_once_when_the_person_comes_back() {
    let mut m = gallery(40);
    m.all();
    let (top, reads) = (shown(&m), m.files.reads());
    let once: std::collections::HashSet<_> = reads.iter().collect();
    assert_eq!(once.len(), reads.len(), "{reads:?}");
    for _ in 0..8 {
        m.wheel(-700.0);
    }
    m.all();
    assert!(!on_page(&m).iter().any(|i| top.contains(i)));
    let far = m.files.reads();
    for _ in 0..9 {
        m.wheel(700.0);
    }
    m.rest();
    assert_eq!(m.offset(), 0.0);
    let page = on_page(&m);
    assert!(
        page.iter().all(|i| shown(&m).contains(i)),
        "a place stands where a picture was"
    );
    m.all();
    let again = m.files.reads();
    let again: Vec<_> = again[far.len()..].iter().filter(|r| reads.contains(r)).collect();
    assert_eq!(again, [""; 0], "a file was read again");
    assert!(far.len() > reads.len());
}

#[test]
fn only_what_depends_on_a_change_is_made_again() {
    let mut m = three();
    mode(&mut m, Mode::Light);
    m.all();
    let started = |m: &MediaWin| m.held.started();
    // The theme: the diagram; the image's file is only asked whether it changed.
    let (was, reads) = (started(&m), m.files.reads().len());
    mode(&mut m, Mode::Dark);
    m.held.go(0);
    m.rest();
    assert_eq!((started(&m), m.files.reads().len()), (was + 1, reads));
    // The source of one block.
    let was = started(&m);
    rewrite(&mut m, "code", "```rust\nfn b() {}\n```");
    m.all();
    // The new code, and one look at the file: the document was read again.
    assert!(started(&m) - was <= 2 + 1, "{}", started(&m) - was);
    assert_eq!(m.files.reads().len(), reads);
    assert!(m.w.has("media-md-flow-c0-open"));
}

#[test]
fn a_file_that_changed_is_read_again_and_one_that_did_not_is_not() {
    let mut m = three();
    let red = m.pixels("media-md-image-p0-open");
    let asked = |m: &MediaWin| {
        m.files
            .asked
            .lock()
            .unwrap()
            .iter()
            .filter(|a| matches!(a, Asked::Stamp(_)))
            .count()
    };
    let was = asked(&m);
    for _ in 0..4 {
        m.frames(140);
        m.all();
    }
    assert!(asked(&m) > was, "nobody looked at the file");
    assert_eq!(m.files.reads().len(), 1);
    m.files.put("a.png", png(60, 30, [0, 0, 200]), 2);
    m.frames(140);
    m.all();
    assert_eq!(m.files.reads().len(), 2);
    assert_ne!(m.pixels("media-md-image-p0-open"), red);
    // It is gone: the window says so.
    m.files.files.lock().unwrap().clear();
    m.frames(140);
    m.all();
    assert_eq!(m.w.says("media-md-image-p0-why"), text_of("image_missing"));
    // And it is back.
    m.files.put("a.png", png(60, 30, [200, 0, 0]), 3);
    m.frames(140);
    m.all();
    assert_eq!(m.pixels("media-md-image-p0-open"), red);
}

#[test]
fn a_picture_made_for_the_theme_before_never_covers_the_one_of_now() {
    let mut m = MediaWin::over(document(vec![text_block("flow", FLOW)]), PAGE, Files::default());
    let key = "media-md-flow-c0-open";
    mode(&mut m, Mode::Light);
    m.all();
    let light = m.pixels(key);
    mode(&mut m, Mode::Dark);
    m.all();
    let dark = m.pixels(key);
    assert_ne!(light, dark);
    // The page of a third size: both jobs of it wait.
    let narrow = |m: &mut MediaWin| m.w.rt.set_viewport((560.0, 700.0), 1.0);
    narrow(&mut m);
    mode(&mut m, Mode::Light);
    mode(&mut m, Mode::Dark);
    let n = m.held.len();
    assert!(n >= 2, "{n}");
    // The newest comes first, then the older ones.
    (0..n).rev().for_each(|i| m.held.go(i));
    m.rest();
    m.all();
    let mean = |p: &[u8]| {
        p.chunks(4)
            .filter(|c| c[3] == 255)
            .map(|c| u64::from(c[0]))
            .max()
            .unwrap()
    };
    assert_eq!(mean(&m.pixels(key)), mean(&dark), "the light one came over it");
}

/// Back to what is kept before the other one is done, and the other one ends last.
#[rstest::rstest]
#[case::theme(|m: &mut MediaWin| mode(m, Mode::Dark), |m: &mut MediaWin| mode(m, Mode::Light))]
#[case::width(|m: &mut MediaWin| wide(m, 560.0), |m: &mut MediaWin| wide(m, PAGE.0))]
fn a_diagram_of_a_theme_or_width_the_person_left_never_covers_the_one_of_now(
    #[case] away: fn(&mut MediaWin),
    #[case] back: fn(&mut MediaWin),
) {
    let mut m = MediaWin::over(document(vec![text_block("flow", FLOW)]), PAGE, Files::default());
    let key = "media-md-flow-c0-open";
    mode(&mut m, Mode::Light);
    m.all();
    let was = m.pixels(key);
    away(&mut m);
    back(&mut m);
    assert_eq!(m.held.len(), 1, "only the other one is made");
    m.held.go(0);
    m.rest();
    assert_eq!(m.held.len(), 0, "the kept one is used");
    assert!(m.pixels(key) == was, "the other one came over it");
}

fn wide(m: &mut MediaWin, w: f32) {
    m.w.rt.set_viewport((w, PAGE.1), 1.0);
    m.rest();
}

#[test]
fn a_block_that_left_the_document_asks_for_nothing() {
    let mut m = three();
    m.w.host.set_document(document(vec![text_block("other", "Words.")]));
    m.rest();
    let was = m.held.started();
    m.frames(300);
    assert_eq!((m.held.started(), m.held.len()), (was, 0));
}
