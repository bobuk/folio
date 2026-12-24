//! Writers of SPEC §4: cooperating writers under the lock lose nothing; a plain editor's
//! change merges three ways; a clash keeps the file's version and puts folio's into a
//! conflict file; an old copy saved over the file is noticed.

use std::path::Path;

use folio::host::{self, DocFile, HostError, Paths};
use folio_core::{Kind, MessageId, MessageKind, Op, ThreadId};

mod common;
use common::{Sandbox, sandbox};

const DOC: &str = "---\nfolio: 1\nstate: open\n---\n\n## A {#a}\n\nAlpha.\n\n## B {#b}\n\nBeta.\n";

fn setup() -> (Sandbox, DocFile) {
    let d = sandbox();
    let file = d.doc("doc.md");
    host::replace(&file, DOC).unwrap();
    (d, file)
}

fn ask(block: &str, text: &str) -> Op {
    Op::person(Kind::Ask {
        thread: None,
        block: block.into(),
        range: None,
        text: text.into(),
        kind: MessageKind::Question,
    })
}

fn answer(n: u32, text: &str) -> Op {
    let t = ThreadId::from_number(n).unwrap();
    Op::agent(Kind::Answer {
        thread: t.clone(),
        to: Some(MessageId::new(t, 1)),
        text: text.into(),
    })
}

fn read(file: &Path) -> String {
    std::fs::read_to_string(file).unwrap()
}

#[test]
fn cooperating_writers_under_the_lock_lose_nothing() {
    let (_d, file) = setup();
    std::thread::scope(|s| {
        for i in 0..8 {
            let file = &file;
            s.spawn(move || host::apply(file, ask("a", &format!("question {i}")), 1).unwrap());
        }
    });
    let doc = host::read(&file).unwrap().doc;
    assert_eq!(doc.threads.len(), 8);
    assert_eq!(host::events_since(&file, None).1, 8, "eight question events");
}

#[test]
fn an_editors_change_and_an_op_both_stay() {
    let (_d, file) = setup();
    host::apply(&file, ask("a", "why?"), 1).unwrap();
    std::fs::write(&file, read(&file).replace("Beta.", "Beta, by hand.")).unwrap();
    let a = host::apply(&file, answer(1, "because"), 2).unwrap();
    assert!(a.conflict.is_none() && a.lost.is_empty());
    let text = read(&file);
    assert!(text.contains("Beta, by hand.") && text.contains("a> because"), "{text}");
    assert_eq!(a.events, vec![], "the agent's own answer is no event");
}

#[test]
fn a_clash_keeps_the_file_and_puts_folios_version_aside() {
    let (_d, file) = setup();
    std::fs::write(&file, read(&file).replace("Alpha.", "Alpha, by hand.")).unwrap();
    let edit = Op::person(Kind::Edit {
        block: "a".into(),
        base: None,
        text: "Alpha, in the window.".into(),
    });
    // The window's edit was made on the version folio wrote (the base).
    let base = std::fs::read_to_string(Paths::of(&file).base()).unwrap();
    assert!(base.contains("Alpha."));
    let err = host::apply(&file, edit, 3).unwrap_err();
    let HostError::Clash { what, kept } = &err else {
        panic!("{err}")
    };
    assert_eq!(what, "block a");
    assert_eq!(err.exit_code(), 5);
    assert!(read(&file).contains("Alpha, by hand."));
    assert!(read(kept).contains("Alpha, in the window."), "{}", read(kept));
}

#[test]
fn an_old_copy_saved_over_the_file_is_noticed() {
    let (_d, file) = setup();
    host::apply(&file, ask("a", "why?"), 1).unwrap();
    let old = read(&file);
    host::apply(&file, answer(1, "because"), 2).unwrap();
    // An editor that never reloaded saves its old buffer with an edit.
    std::fs::write(&file, old.replace("Beta.", "Beta, by hand.")).unwrap();
    let a = host::apply(&file, ask("b", "and this?"), 3).unwrap();
    assert_eq!(a.lost, ["message t0001.2"]);
    let kept = a.conflict.unwrap();
    assert!(
        read(&kept).contains("a> because"),
        "the lost answer is kept: {}",
        read(&kept)
    );
    let text = read(&file);
    assert!(text.contains("Beta, by hand.") && text.contains("and this?") && !text.contains("because"));
}

#[test]
fn a_question_typed_by_hand_and_one_from_folio_get_two_ids() {
    let (_d, file) = setup();
    host::apply(&file, ask("b", "first"), 1).unwrap();
    std::fs::write(&file, read(&file).replace("Alpha.\n", "Alpha.\n\nq> typed\n")).unwrap();
    // folio's op is made on its base, where t0002 is free; the file has t0002 typed by hand.
    host::apply(&file, ask("b", "from folio"), 2).unwrap();
    let doc = host::read(&file).unwrap().doc;
    let ids: Vec<String> = doc.threads.iter().map(|t| t.id.to_string()).collect();
    assert_eq!(ids.len(), 3, "{ids:?}\n{}", read(&file));
    assert!(read(&file).contains("q> {#t0002.1}\nq> typed"), "{}", read(&file));
}

#[cfg(feature = "window")]
#[test]
fn the_window_host_sees_the_file_and_the_agent() {
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::Duration;

    use folio_ui::Host;

    let (_d, file) = setup();
    let h = folio::window::FileHost::new(&file);
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    h.watch(Arc::new(move || {
        let _ = tx.lock().unwrap().send(());
    }));
    h.apply(ask("a", "why?")).unwrap();
    rx.recv_timeout(Duration::from_secs(10)).expect("own writes notify");
    let snap = h.snapshot();
    assert_eq!(snap.document.threads.len(), 1);
    assert!(snap.readiness.ready(), "standalone: open threads do not hold Done");
    while rx.try_recv().is_ok() {}
    host::working(
        &file,
        &MessageId::new(ThreadId::from_number(1).unwrap(), 1),
        Some("reads"),
        5,
    )
    .unwrap();
    rx.recv_timeout(Duration::from_secs(10))
        .expect("a status change notifies");
    let agent = h.snapshot().agent;
    assert_eq!(agent.active, Some(5));
    assert_eq!(agent.last_seen, None, "a `working` call is no heartbeat of a reader");
    assert_eq!(agent.working.values().next().unwrap().note, "reads");
    let mut op = answer(1, "x");
    op.by = folio_core::Author::Person;
    let refused = h.apply(op).unwrap_err();
    assert_eq!(refused.rule(), "rights", "the person may not answer");
}
