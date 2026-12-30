//! The preview of the tasks in the window, headless, over a desk in memory that keeps what the
//! real one keeps: when it shows, what the person changes in it, and what a creation needs.

mod common;

#[path = "tasks/changes.rs"]
mod changes;
#[path = "tasks/desk.rs"]
mod desk;
#[path = "tasks/sending.rs"]
mod sending;

use std::sync::Arc;

use common::{SIZE, Win, clock, open};
use desk::FakeDesk;
use folio_core::markdown::parse;
use folio_core::{Changes, Document, Error, Kind, Op, Policy};
use folio_ui::{CALM, Host, MemoryHost, Notify, Options, Snapshot, Window};
use rstest::rstest;
use rune::{App, Env, Key, Mods};

const PLAN: &str = "---
folio: 1
title: Offline notes
state: open
---

## Goal {#goal}

Notes open with no network.

## Store {#store .decision by=agent}

Where do notes live?

- [x] a) SQLite {rec}
- [ ] b) Files
- own:

One store.

## Icon {#icon .decision by=agent}

Which icon?

- [x] a) A sheet
- own:

It is small.

## Steps {#steps depends_on=store}

1. Make a table.
2. Read it first.

## Release {#release .steps depends_on=steps}

Ship it on Monday.
";

fn document() -> Document {
    let p = parse(PLAN);
    assert!(p.folio, "{:?}", p.diagnostics);
    p.doc
}

fn finish(host: &MemoryHost) {
    host.apply(Op::person(Kind::Done { at: 1_000 })).unwrap();
}

/// A window over the finished plan with its preview open.
fn finished() -> (Win, Arc<FakeDesk>) {
    let host = MemoryHost::new(document(), Policy::standalone());
    finish(&host);
    let desk = FakeDesk::over(&host);
    let w = open(
        host.with_tasks(desk.clone()),
        Some(Box::new(Window::with_tasks_open)),
        SIZE,
    );
    assert!(w.has("tasks"));
    (w, desk)
}

/// The window of a review: it closes on Done where nothing keeps it.
fn review(h: impl Host, inner: MemoryHost) -> Win {
    let options = Options {
        close_on_done: true,
        ..Options::default()
    };
    let mut rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(h, options, clock))
        .headless_runtime(SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    let mut w = Win {
        rt,
        host: inner,
        t: 0.0,
    };
    w.settle();
    w
}

/// A host as they were before there were tasks: only what the trait demands.
struct OldHost(MemoryHost);

impl Host for OldHost {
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

#[test]
fn a_host_without_tasks_has_its_window_as_before() {
    let host = MemoryHost::new(document(), Policy::standalone());
    let mut w = common::open_host(OldHost(host.clone()), host.clone(), SIZE);
    finish(&host);
    w.settle();
    assert!(!w.has("tasks") && !w.has("tasks-open") && w.has("page"));

    let host = MemoryHost::new(document(), Policy::standalone());
    let mut w = review(OldHost(host.clone()), host.clone());
    assert!(!w.closes());
    finish(&host);
    w.settle();
    assert!(w.closes(), "a review of an old host ends with the document");
}

#[test]
fn done_alone_opens_no_tasks_and_done_and_tasks_opens_their_preview() {
    // Done closes the window, as with no tasks.
    let host = MemoryHost::new(document(), Policy::standalone());
    let desk = FakeDesk::over(&host);
    let mut w = open(host.clone().with_tasks(desk.clone()), None, SIZE);
    assert!(!w.has("tasks") && !w.has("tasks-open") && w.has("done-tasks"));
    w.cmd(Key::Command('d'));
    w.settle();
    assert!(host.document().done() && !w.has("tasks") && w.closes());

    // The other button finishes too, and stays for the preview.
    let host = MemoryHost::new(document(), Policy::standalone());
    let desk = FakeDesk::over(&host);
    let mut w = open(host.clone().with_tasks(desk.clone()), None, SIZE);
    w.press("done-tasks");
    w.settle();
    assert!(host.document().done() && w.has("tasks") && !w.closes());
    w.press("tasks-close");
    assert!(!w.has("tasks") && w.has("page") && !w.closes());
    assert!(host.document().done(), "to close the preview opened the document again");
    w.press("tasks-open");
    assert!(w.has("tasks"), "it opens again");
    host.apply(Op::person(Kind::Reopen)).unwrap();
    w.settle();
    assert!(!w.has("tasks") && !w.has("tasks-open"), "an open document has none");
    assert_eq!((desk.created(), desk.edits()), (0, 0));
}

/// A document with no steps has only Done.
#[test]
fn done_and_tasks_is_there_only_with_steps_and_when_nothing_holds_done() {
    let shows = |doc: Document| {
        let host = MemoryHost::new(doc, Policy::standalone());
        let desk = FakeDesk::over(&host);
        open(host.with_tasks(desk), None, SIZE).has("done-tasks")
    };
    let mut plain = document();
    plain.blocks.retain(|b| b.id == "goal");
    let mut held = document();
    held.blocks[0].rewrite = true;
    assert_eq!([shows(document()), shows(plain), shows(held)], [true, false, false]);
}

/// The agent takes the last thing away while the person is at «Next»: the buttons that come to its
/// place take no press for 0.4 seconds, and keep none for later.
#[rstest]
fn a_press_meant_for_next_does_not_finish_the_document(#[values("done", "done-tasks")] button: &str) {
    let mut held = document();
    held.blocks[0].rewrite = true;
    let host = MemoryHost::new(held, Policy::standalone()).with_navigation();
    let desk = FakeDesk::over(&host);
    let mut w = open(host.clone().with_tasks(desk.clone()), None, SIZE);
    assert!(w.has("nav-next") && !w.has("done-tasks"));
    let start = w.rt.clock();
    let at = |w: &mut Win, t: f64| w.rt.frame(start + t - w.rt.clock());
    let press = |w: &mut Win| {
        let (x, y) = w.rt.find(button).unwrap();
        w.rt.pointer_down(x, y);
        w.rt.pointer_up(x, y);
    };
    host.set_document(document());
    at(&mut w, 0.0);
    at(&mut w, 0.01);
    assert!(w.has("done-tasks") && !w.has("nav-next"));
    press(&mut w);
    at(&mut w, 0.02);
    at(&mut w, 0.2);
    // Another snapshot and a redraw do not start the time again.
    let mut renamed = document();
    renamed.meta.title = Some("Offline notes, again".into());
    host.set_document(renamed);
    at(&mut w, CALM - 0.02);
    press(&mut w);
    at(&mut w, CALM - 0.01);
    assert!(!host.document().done());
    at(&mut w, CALM + 0.02);
    at(&mut w, CALM + 0.03);
    assert!(
        !host.document().done() && host.applied().is_empty(),
        "an early press was kept"
    );
    press(&mut w);
    at(&mut w, CALM + 0.04);
    assert!(host.document().done());
    assert_eq!((w.has("tasks"), desk.created()), (button == "done-tasks", 0));
}

#[test]
fn a_document_that_was_done_before_opens_as_a_document() {
    let host = MemoryHost::new(document(), Policy::standalone());
    finish(&host);
    let desk = FakeDesk::over(&host);
    let w = open(host.with_tasks(desk), None, SIZE);
    assert!(!w.has("tasks") && w.has("tasks-open"));
}

#[test]
fn a_review_closes_after_done_and_stays_for_tasks_the_person_asked_for() {
    let host = MemoryHost::new(document(), Policy::standalone());
    let desk = FakeDesk::over(&host);
    let mut w = review(host.clone().with_tasks(desk.clone()), host.clone());
    finish(&host);
    w.settle();
    assert!(!w.has("tasks") && w.closes(), "Done from elsewhere opened the preview");

    let host = MemoryHost::new(document(), Policy::standalone());
    let desk = FakeDesk::over(&host);
    let mut w = review(host.clone().with_tasks(desk.clone()), host.clone());
    w.press("done-tasks");
    w.settle();
    assert!(w.has("tasks") && !w.closes());
    w.key(Key::Escape, Mods::default());
    w.settle();
    assert!(w.closes(), "a review ends when the person leaves the tasks");
    assert!(host.document().done());
    assert_eq!((desk.created(), desk.edits()), (0, 0), "to leave creates nothing");
}

/// Where the person may change a done document, a window opened on one is for the document.
#[test]
fn a_review_of_a_done_document_that_may_be_changed_shows_it_and_stays() {
    let host = MemoryHost::new(document(), Policy::standalone().with_done_edits());
    finish(&host);
    let desk = FakeDesk::over(&host);
    let mut w = review(host.clone().with_tasks(desk), host);
    assert!(!w.has("tasks") && w.has("page") && !w.closes());
    w.press("tasks-open");
    w.press("tasks-close");
    w.settle();
    assert!(w.has("page") && !w.closes(), "it closed with the preview");
}

#[test]
fn a_task_shows_its_whole_words_and_everything_that_goes_with_it() {
    let (mut w, _) = finished();
    let ids = w.ids();
    assert_eq!(ids.len(), 3);
    w.drag_words(&format!("task-{}", ids[0]), "Make a table.", 0);
    assert_eq!(w.rt.selected_text().as_deref(), Some("Make a table."));
    let words = w.words(&format!("task-{}", ids[0]));
    for part in [
        "1. Make a table",
        "Make a table.",
        "Where do notes live?",
        "SQLite",
        "#steps",
    ] {
        assert!(words.contains(part), "no «{part}» in {words}");
    }
    let before = w.words(&format!("task-before-{}", ids[2]));
    assert!(before.contains("1. Make a table") && before.contains("2. Read it first"));
    assert!(
        w.words("tasks-decisions").contains("Which icon?"),
        "a decision of no task"
    );
}
