//! A host that says nothing about the parts of a decision: the window it had, and its ops.

use folio_core::Error;
use folio_ui::{Host, LookChoice, Mode, Notify, Snapshot, sample};

use super::*;

/// Only what a host must have.
struct Legacy(MemoryHost);

impl Host for Legacy {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn apply(&self, op: Op) -> Result<folio_core::Changes, Error> {
        self.0.apply(op)
    }

    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }
}

fn legacy(doc: Document) -> Win {
    let host = MemoryHost::new(doc, Policy::standalone());
    open_over(Legacy(host.clone()), host, None, SIZE)
}

/// Everything drawn, with its box and its words.
fn drawn(w: &Win) -> Vec<String> {
    let els = w.rt.elements();
    let line = |e: &rune::ElementInfo| format!("{} {:?} {:?} {:?} {:?}", e.path, e.rect, e.fill, e.text_style, e.text);
    els.iter().map(line).collect()
}

#[test]
fn a_host_with_no_new_methods_draws_as_the_one_before() {
    // `tests/drawn.rs` holds the memory host with the parts off to its old snapshots; a host
    // that implements nothing new draws the same, and the parts draw another page.
    for mode in [Mode::Light, Mode::Dark] {
        let look = move |mut w: Win| {
            w.rt.update(move |s, _| {
                s.options.look = LookChoice {
                    mode: Some(mode),
                    ..LookChoice::default()
                }
            });
            w.settle();
            w
        };
        let old = look(open(
            MemoryHost::new(sample::document(), Policy::standalone()),
            None,
            SIZE,
        ));
        let bare = look(legacy(sample::document()));
        assert_eq!(drawn(&bare), drawn(&old));
        assert!(!drawn(&bare).iter().any(|l| l.contains("/part-")));
        let parts = look(opened(sample::document()));
        assert!(drawn(&parts).iter().any(|l| l.contains("/part-question-x-r1")));
    }
}

#[test]
fn a_host_with_no_new_methods_keeps_its_ops() {
    let mut w = legacy(store(false));
    let base = block(&w).content_version();
    // The choice comes with the press, with no wait for a second click.
    let (x, y) = w.rt.find("opt-store-1").unwrap();
    w.rt.pointer_down(x, y);
    w.rt.pointer_up(x, y);
    w.rt.frame(0.01);
    let pick = Op::person(Kind::Pick {
        block: "store".into(),
        option: 1,
        base: Some(base),
    });
    assert_eq!(w.host.applied(), [pick]);
    // Its own answer opens by its row, and a question is on the whole decision.
    w.press("own-store");
    assert!(w.rt.state.editor.take().is_some());
    w.settle();
    w.press("ask-store");
    w.type_text("why?");
    w.press("ask-send");
    let ask = Op::person(Kind::Ask {
        thread: None,
        block: "store".into(),
        range: None,
        text: "why?".into(),
        kind: Default::default(),
    });
    assert_eq!(w.last_op(), Some(ask));
    assert_eq!(now(&w).options[1].id, None, "an option got an id nobody asked for");
}
