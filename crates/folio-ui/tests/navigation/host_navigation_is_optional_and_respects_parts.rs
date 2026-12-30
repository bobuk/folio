//! A host's own parts and keys come first, and a host that turns nothing on has the window it had.

use folio_core::{Op, Policy};
use folio_ui::{Host, MemoryHost, NoParts, Notify, Parts, Snapshot, Window, sample};
use rune::{El, Key, KeyEvent, Mods, Tx, el, text};

use crate::common::*;

/// A host's parts that take Escape and ⌘F.
struct Mine;

impl Parts for Mine {
    fn side(&self, _: &Window, _: folio_ui::Look) -> Option<El> {
        Some(rune::col().key("host-side").w(120.0).child(text("side")))
    }
    fn action(&self, _: &Window, _: folio_ui::Look) -> Option<El> {
        Some(text("accept").key("host-accept").on_press(|s: &mut Window| s.done()))
    }
    fn overlay(&self, _: &Window, _: folio_ui::Look) -> Option<El> {
        Some(el().key("host-overlay").size(10.0, 10.0))
    }
    fn on_key(&self, _: &mut Window, ev: &KeyEvent, _: &mut Tx) -> bool {
        ev.key == Key::Escape || ev.is_command('f')
    }
}

#[test]
fn the_hosts_parts_and_keys_come_first() {
    let host = MemoryHost::new(sample::document(), Policy::standalone()).with_navigation();
    let mut w = open(host, Some(Box::new(|w: Window| w.with_parts(Mine))), WIDE);
    for key in ["host-side", "host-accept", "host-overlay", "remaining"] {
        assert!(w.has(key), "no `{key}`");
    }
    assert!(!w.has("done"));
    w.cmd(Key::Command('f'));
    assert!(!w.has("search"), "⌘F is the host's");
    w.cmd(Key::Command('/'));
    w.key(Key::Escape, Mods::default());
    assert!(w.has("help"), "Escape is the host's");
    w.press("help-close");
    w.press("nav-search");
    w.key(Key::Escape, Mods::default());
    assert!(w.has("search"));
    w.press("host-accept");
    assert!(!w.host.document().done());
    w.press("remaining");
    w.press("hold-decision-r1");
    assert_eq!(w.focus().as_deref(), Some("decision-r1"));
}

/// A host written before the outline, the search and the way to what waits.
struct Old(MemoryHost);

impl Host for Old {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }
    fn apply(&self, op: Op) -> Result<folio_core::Changes, folio_core::Error> {
        self.0.apply(op)
    }
    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }
}

#[test]
fn an_old_host_has_the_window_it_had() {
    let host = Old(MemoryHost::new(sample::document(), Policy::standalone()));
    assert!(!host.outline() && !host.search() && !host.attention());
    let mut rt = rune::App::new(folio_ui::spec())
        .init(move || Window::with_clock(host, Default::default(), clock).with_parts(NoParts))
        .headless_runtime(WIDE, rune::Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(2.0);
    let keys =
        |rt: &rune::Runtime<Window>| -> Vec<String> { rt.elements().into_iter().filter_map(|e| e.key).collect() };
    let before = keys(&rt);
    let mods = Mods {
        cmd: true,
        shift: true,
        ..Default::default()
    };
    for (c, mods) in [
        ('o', mods),
        ('j', mods),
        ('f', Mods { shift: false, ..mods }),
        ('/', mods),
    ] {
        rt.key(KeyEvent {
            key: Key::Command(c),
            mods,
        });
        rt.frame(4.0);
    }
    assert_eq!(keys(&rt), before);
    assert!(
        !before
            .iter()
            .any(|k| k.starts_with("nav-") || k == "main" || k == "outline")
    );
}
