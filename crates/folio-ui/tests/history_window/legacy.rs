//! A host written before the history compiles as it is, and its window is as it was.

use folio_core::{Changes, Error, Op};
use folio_ui::{Host, Notify, Snapshot};
use rune::{Key, KeyEvent, Mods};

use super::*;

/// The methods a host had to have before, and no other.
struct Legacy(MemoryHost);

impl Host for Legacy {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.0.apply(op)
    }

    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }
}

fn legacy() -> Win {
    let h = MemoryHost::new(plan(), Policy::cm());
    open_over(Legacy(h.clone()), h, None, SIZE)
}

#[test]
fn it_has_no_new_control_and_every_old_one() {
    let mut w = legacy();
    for b in ["goal", "store", "steps"] {
        assert!(w.has(&format!("ask-{b}")));
        assert!(!w.has(&format!("history-{b}")));
    }
    w.press("opt-store-1");
    w.settle();
    assert_eq!(w.host.applied().len(), 1, "an op goes through `apply`");
    assert!(!w.has("history-unsaved") && !w.has("undo-panel"));
}

#[test]
fn cmd_z_stays_the_hosts() {
    let mut w = legacy();
    w.press("opt-store-1");
    w.settle();
    let ops = w.host.applied().len();
    let taken = |w: &mut Win| {
        let mut out = true;
        w.rt.update(|s, tx| {
            let ev = KeyEvent {
                key: Key::Command('z'),
                mods: Mods {
                    cmd: true,
                    ..Mods::default()
                },
            };
            out = folio_ui::on_key(s, &ev, tx);
        });
        out
    };
    assert!(!taken(&mut w));
    w.settle();
    assert_eq!(w.host.applied().len(), ops);
    assert!(!w.has("undo-panel"));
    assert!(
        taken(&mut opened(&host())),
        "a host with the history gives it to the window"
    );
}

#[test]
fn its_help_names_no_key_it_does_not_have() {
    let with = |h: MemoryHost| {
        let mut w = opened(&h);
        w.cmd(Key::Command('/'));
        w.has("help-key_undo")
    };
    assert!(with(host()));
    assert!(!with(MemoryHost::new(plan(), Policy::cm()).with_navigation()));
}

#[test]
fn a_host_that_only_answers_apply_gives_no_versions_and_refuses_to_go_back() {
    let h = Legacy(MemoryHost::new(plan(), Policy::cm()));
    assert!(!h.history());
    assert_eq!(h.block_history("goal"), BlockHistory::default());
    let r = folio_core::Revert::Restore {
        block: "goal".into(),
        version: 1,
    };
    assert!(h.preview(&r).is_err());
    assert!(h.revert(&r, &folio_core::Preview::default()).is_err());
}
