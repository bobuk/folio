//! When code, diagrams and images are made (SPEC §7): off the window's thread, what is on the page
//! first, within the limits, once, and again only when something they depend on changed. What came
//! late never moves the text the person reads. The jobs wait until the test lets them go.

#[path = "media_schedule/again.rs"]
mod again;
mod common;
#[path = "common/media.rs"]
mod held;
#[path = "media_schedule/large.rs"]
mod large;
#[path = "media_schedule/open.rs"]
mod open_picture;
#[path = "media_schedule/still.rs"]
mod still;

use common::*;
use folio_core::{Block, Document};
use held::{Files, MediaWin, png};

pub const PAGE: (f32, f32) = (900.0, 700.0);

pub fn document(blocks: Vec<Block>) -> Document {
    Document {
        blocks,
        ..Document::default()
    }
}

/// Block `i` shows image `i`, 400 × 200.
pub fn gallery(n: usize) -> MediaWin {
    let files = Files::default();
    let blocks = (0..n).map(|i| {
        files.put(&name(i), png(400, 200, [i as u8, 90, 90]), 1);
        text_block(&format!("b{i}"), &format!("![Picture {i}]({})", name(i)))
    });
    let doc = document(blocks.collect());
    MediaWin::over(doc, PAGE, files)
}

pub fn name(i: usize) -> String {
    format!("{i}.png")
}

/// The numbers of the images that show, in the order of the page.
pub fn shown(m: &MediaWin) -> Vec<usize> {
    let all = m.keys("media-md-b").into_iter();
    all.filter_map(|k| number(&k, "-open")).collect()
}

fn number(key: &str, end: &str) -> Option<usize> {
    key.strip_prefix("media-md-b")?
        .strip_suffix(end)?
        .strip_suffix("-p0")?
        .parse()
        .ok()
}

/// The numbers of the images whose frame is on the page now.
pub fn on_page(m: &MediaWin) -> Vec<usize> {
    let els = m.w.rt.elements();
    let of = |key: &str| els.iter().find(|e| e.key.as_deref() == Some(key));
    let [_, top, _, h] = of("page").unwrap().rect;
    let mine = els
        .iter()
        .filter_map(|e| Some((number(e.key.as_deref()?, "")?, e.rect)));
    let seen = mine.filter(|(_, [_, y, _, eh])| y + eh > top && *y < top + h);
    seen.map(|(i, _)| i).collect()
}
