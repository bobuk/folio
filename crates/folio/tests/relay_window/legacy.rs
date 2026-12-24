//! Hosts that know nothing of sharing: CM's, the one in memory, and folio's own without it.

use folio::window::FileHost;
use folio_ui::{Host, MemoryHost};
use rune::Key;

use super::controls::{SIZE, window};
use crate::common::names;
use crate::common::window::Win;
use crate::relay_common::desk;

fn shares(w: &Win) -> Vec<String> {
    let keys = w.rt.elements().into_iter().filter_map(|e| e.key);
    keys.filter(|k| k.starts_with("share")).collect()
}

pub fn no_controls() {
    let d = desk();
    let state = d.computer.home().state().join("share");
    std::fs::remove_dir_all(&state).unwrap();
    let doc = d.file("a.md", "apple");
    let memory = MemoryHost::new(folio::host::document(&doc).unwrap(), folio::host::POLICY);
    // Neither host says a word of it: the trait's own answer is no.
    assert!(memory.sharing().is_none());
    assert!(FileHost::new(&doc).sharing().is_none());
    for mut w in [Win::open(memory, SIZE), Win::of_file(&doc, SIZE)] {
        assert_eq!(shares(&w), Vec::<String>::new());
        w.rt.update(|s, _| {
            s.toggle_share();
            assert!(!s.share_open());
        });
        w.key(Key::Escape, false);
        assert_eq!(shares(&w), Vec::<String>::new());
    }
    assert!(!state.exists());
    assert!(!names(d.computer.home().state()).iter().any(|n| n.contains("share")));
}

pub fn the_same_page() {
    let d = desk();
    let doc = d.file("a.md", "apple");
    let (mut with, mut without) = (window(&d, &doc), Win::of_file(&doc, SIZE));
    assert_eq!(shares(&with), ["share"], "one button is all until it is pressed");
    let parts = |w: &Win| {
        let els = w.rt.elements().into_iter();
        let other = els.filter(|e| !e.path.split('/').any(|p| p == "bar"));
        other.map(|e| (e.path, e.rect)).collect::<Vec<_>>()
    };
    assert_eq!(parts(&with), parts(&without));
    assert_eq!(with.pixels("page"), without.pixels("page"));
}
