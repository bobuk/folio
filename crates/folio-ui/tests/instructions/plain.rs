//! A host written before the instructions: only the methods a host must have.

use folio_core::{Changes, Error};
use folio_ui::{Notify, Options, Snapshot, Window, sample};
use rune::{App, Env, Runtime};

use super::*;

/// Only the required methods: this must keep compiling.
struct Plain(MemoryHost);

impl Host for Plain {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.0.apply(op)
    }

    fn watch(&self, notify: Notify) {
        self.0.watch(notify)
    }
}

fn plain(doc: Document) -> Win {
    let host = MemoryHost::new(doc, Policy::standalone());
    let h = Plain(host.clone());
    let mut rt: Runtime<Window> = App::new(folio_ui::spec())
        .init(move || Window::with_clock(h, Options::default(), clock))
        .headless_runtime(SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    let mut w = Win { rt, host };
    w.settle();
    w
}

/// The snapshot `standalone.rs` compares with was taken before the instructions.
#[test]
fn the_window_has_the_parts_it_had() {
    let snap = include_str!("../snapshots/standalone__with_no_parts_the_window_has_the_parts_it_had.snap");
    let before = snap.splitn(3, "---\n").nth(2).unwrap().trim_end();
    let w = plain(sample::document());
    let keys = w.keys().into_iter();
    let now: Vec<_> = keys
        .filter(|k| !["own-", "top-", "body-"].iter().any(|new| k.starts_with(new)))
        .collect();
    assert_eq!(now.join("\n"), before);
}

#[test]
fn a_document_with_instructions_gets_no_new_parts() {
    let mut w = plain(four_states());
    w.press("thread-t0001");
    w.ask_on("steps");
    let new = [
        "ask-kind",
        "reply-kind-",
        "sent-",
        "state-",
        "kind-",
        "report-",
        "open-",
        "instructions-left",
        "inherited-left",
    ];
    for k in w.keys() {
        assert!(!new.iter().any(|n| k.starts_with(n)), "`{k}` is new");
    }
    assert!(w.has("msg-t0001.3"));
}

#[test]
fn every_message_it_sends_is_a_question() {
    let mut w = plain(plan());
    w.ask_on("goal");
    w.type_text("Why?");
    w.shortcut();
    w.cmd(Key::Enter);
    assert_eq!(w.last_op(), Some(ask("goal", "Why?", MessageKind::Question)));
    w.press("reply-t0001");
    w.type_text("And how?");
    w.shortcut();
    w.cmd(Key::Enter);
    assert_eq!(w.kinds(1), [Some(MessageKind::Question); 2]);
}
