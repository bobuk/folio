//! The window over the real file: what the person presses there is in the file, its history and its
//! events, as from any other writer.
#![cfg(feature = "window")]

use folio::host::EventKind;
use folio::window::FileHost;
use folio_ui::{Host, Options, Window};
use rune::{App, Env, Key, KeyEvent, Mods, Runtime};

use super::common::notes::*;

struct Win {
    rt: Runtime<Window>,
    t: f64,
}

impl Win {
    fn over(n: &Notes) -> Win {
        let host = FileHost::new(&n.file()).with_calls(None).with_prefs(None);
        assert!(host.history());
        let rt = App::new(folio_ui::spec())
            .init(move || Window::with_clock(host, Options::default(), || 1_000_000))
            .headless_runtime((960.0, 2600.0), Env::new(true, 1.0));
        let mut w = Win { rt, t: 0.0 };
        w.settle();
        w.settle();
        w
    }

    fn settle(&mut self) {
        self.t += 2.0;
        self.rt.frame(self.t);
    }

    fn press(&mut self, key: &str) {
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
        self.settle();
    }

    fn undo(&mut self) {
        let mods = Mods {
            cmd: true,
            ..Default::default()
        };
        let key = Key::Command('z');
        self.rt.key(KeyEvent { key, mods });
        self.settle();
        self.settle();
    }

    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }
}

fn events(n: &Notes) -> Vec<EventKind> {
    n.log().iter().map(|e| e.event).collect()
}

#[test]
fn a_version_put_back_in_the_window_and_undone_is_in_the_file() {
    let n = notes();
    n.revise("goal", "One.", 10);
    let revised = (n.text(), n.sidecars());
    let mut w = Win::over(&n);
    w.press("history-goal");
    w.press("version-1");
    assert_eq!(n.text(), revised.0, "looking writes nothing");
    assert!(events(&n).is_empty());

    w.press("version-restore");
    assert_eq!(n.body("goal"), "Keep every note in one place.");
    assert_eq!(events(&n), [EventKind::Restore]);
    assert!(w.has("version-3"), "the restored version is a new one");

    w.undo();
    assert_eq!(n.body("goal"), "One.");
    assert_eq!(events(&n), [EventKind::Restore, EventKind::Undo]);
    assert_eq!(n.history("goal").versions.len(), 4);
    w.undo();
    assert_eq!(events(&n).len(), 2, "there is nothing more to take back");
}

#[test]
fn a_choice_the_agent_works_on_is_undone_after_the_person_saw_it() {
    let n = notes();
    let mut w = Win::over(&n);
    w.press("opt-store-1");
    assert_eq!(events(&n), [EventKind::Pick]);
    n.working("store", 1, false, folio::host::now()).unwrap();
    let before = n.text();
    w.undo();
    assert!(w.has("undo-yes"));
    assert_eq!(n.text(), before, "it only asks");
    w.press("undo-yes");
    assert_eq!(events(&n), [EventKind::Pick, EventKind::Undo]);
    assert_eq!(n.body("store"), "Where do notes live? [a]");
    // A window opened again has no list of what was done in another one.
    let mut again = Win::over(&n);
    again.undo();
    assert_eq!(events(&n).len(), 2);
}
