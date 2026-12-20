//! The window follows CM.app's look: the file host reads CM's prefs file (read only) and tells
//! the window when the person picks another theme in CM's Settings.
#![cfg(feature = "window")]

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use folio::host;
use folio_look::{Mode, Saved, ThemeId};
use folio_ui::Host;

const DOC: &str = "---\nfolio: 1\nstate: open\n---\n\n## A {#a}\n\nAlpha.\n";

/// CM's prefs as CM.app writes them (other keys of CM's stay as they are).
fn cm_prefs(theme: &str, mode: &str, size: u32) -> String {
    format!(
        r#"{{"look.files":[],"look.icon":"teal","look.lang":"ru","look.mode":"{mode}","look.text_size":{size},"look.theme":"{theme}"}}"#
    )
}

#[test]
fn the_file_host_gives_cms_look_and_tells_when_it_changes() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("doc.md");
    host::replace(&file, DOC).unwrap();
    // CM's config folder of its own: `io.bobuk.cm/prefs.json`.
    let cm = d.path().join("config").join("io.bobuk.cm");
    std::fs::create_dir_all(&cm).unwrap();
    let prefs = cm.join("prefs.json");
    let first = cm_prefs("catppuccin", "light", 15);
    std::fs::write(&prefs, &first).unwrap();

    let h = folio::window::FileHost::new(&file).with_prefs(Some(prefs.clone()));
    let want = Saved {
        theme: ThemeId::Catppuccin,
        lang: "ru".into(),
        mode: Mode::Light,
        size: 15,
    };
    assert_eq!(h.look(), Some(want));
    assert_eq!(
        std::fs::read_to_string(&prefs).unwrap(),
        first,
        "CM's prefs are read only"
    );

    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    h.watch(Arc::new(move || {
        let _ = tx.lock().unwrap().send(());
    }));
    // CM saves as rune does: a new file renamed over the old one.
    let next = cm.join("prefs.json.tmp");
    std::fs::write(&next, cm_prefs("nord", "dark", 17)).unwrap();
    std::fs::rename(&next, &prefs).unwrap();
    rx.recv_timeout(Duration::from_secs(10))
        .expect("a change of CM's look notifies");
    let look = h.look().unwrap();
    assert_eq!((look.theme, look.mode, look.size), (ThemeId::Nord, Mode::Dark, 17));
}

#[test]
fn with_no_cm_the_window_draws_cms_defaults() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("doc.md");
    host::replace(&file, DOC).unwrap();
    let missing = d.path().join("io.bobuk.cm").join("prefs.json");
    let h = folio::window::FileHost::new(&file).with_prefs(Some(missing));
    assert_eq!(h.look(), None);
    assert_eq!(h.look().unwrap_or_default(), Saved::default());
    assert_eq!(folio::window::FileHost::new(&file).look(), None);
}
