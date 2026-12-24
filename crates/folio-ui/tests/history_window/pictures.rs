//! The versions and ⌘Z where the host shows code, diagrams and images too.

use std::sync::Arc;

use folio_core::Kind;
use folio_ui::Window;
use rune::Key;

use super::held::{Files, MediaWin, png};
use super::*;

const RED: &str = "![A red box](images/red.png)";

/// The window over a picture in `goal`.
fn opened_with_picture() -> MediaWin {
    let files = Files::default();
    files.put("images/red.png", png(300, 150, [200, 30, 30]), 1);
    let mut doc = plan();
    doc.blocks[0] = text_block("goal", RED);
    let files = Arc::new(files);
    let h = MemoryHost::new(doc, Policy::cm())
        .with_history()
        .with_images(files.clone());
    let mut m = MediaWin::with(h.clone(), h, SIZE, files);
    m.all();
    m
}

fn edit(m: &mut MediaWin, block: &str, text: &str) {
    let kind = Kind::Edit {
        block: block.into(),
        base: None,
        text: text.into(),
    };
    m.w.rt
        .update(move |s: &mut Window, _| assert!(s.op(kind.clone(), None)));
    m.all();
}

#[test]
fn undo_waits_while_a_picture_covers_the_page() {
    let mut m = opened_with_picture();
    edit(&mut m, "steps", "Mine.");
    m.press("media-md-goal-p0-open");
    m.all();
    assert!(m.w.has("media-zoom"));
    m.w.cmd(Key::Command('z'));
    assert_eq!(body(&m.w, "steps"), "Mine.");
    assert!(m.w.host.reverts().is_empty() && m.w.has("media-zoom"));
    m.press("image-preview-close");
    m.frames(60);
    m.w.cmd(Key::Command('z'));
    assert_eq!(body(&m.w, "steps"), "Write the reader.");
}

#[test]
fn a_version_with_a_picture_is_compared_by_its_source_and_put_back() {
    let mut m = opened_with_picture();
    let old = version(1, Writer::Agent, Cause::First, said(RED));
    let new = version(2, Writer::Person, Cause::Edited, said("Words."));
    edit(&mut m, "goal", "Words.");
    let versions = vec![new, old];
    let h = BlockHistory {
        versions,
        ..BlockHistory::default()
    };
    m.w.host.set_history("goal", h);
    m.press("history-goal");
    m.press("version-1");
    assert!(m.w.words("version-view").contains("images/red.png"));
    m.press("version-restore");
    m.all();
    assert_eq!(body(&m.w, "goal"), RED);
    assert!(m.w.has("media-md-goal-p0-open"), "the picture is on the page again");
}
