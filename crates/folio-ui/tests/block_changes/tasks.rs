//! The preview of the tasks stands in place of the document: what changed under it is not seen.

use std::sync::Arc;

use folio_core::tasks::{Approval, Destination, Edit, EditError, Preview};
use folio_core::{Kind, Op};
use folio_ui::{Host, Notify, TaskDesk, Window};
use rune::{Key, Mods};

use super::*;

const NONE: [&str; 0] = [];

/// A desk with nothing on it.
struct Desk;

impl TaskDesk for Desk {
    fn preview(&self) -> Result<Preview, String> {
        Err("No tasks here.".into())
    }
    fn watch(&self, _: Notify) {}
    fn edit(&self, _: &Edit) -> Result<(), EditError> {
        Ok(())
    }
    fn choose(&self, _: &Destination) -> Result<(), EditError> {
        Ok(())
    }
    fn create(&self, _: &Approval) {}
}

fn text(t: &str) -> Document {
    let mut d = doc(vec![text_block("a", t), text_block("z", "Other words.")]);
    d.meta.state = folio_core::DocState::Done;
    d
}

/// A finished document the agent changed, opened on the preview of its tasks.
fn under_tasks() -> Win {
    let (was, now) = (text("one old"), text("one new"));
    let host = MemoryHost::new(now.clone(), Policy::standalone())
        .with_navigation()
        .with_decision_parts()
        .with_tasks(Arc::new(Desk));
    host.set_changes(now.clone(), changes(&was, &now, "v1"));
    let mut w = open(host, Some(Box::new(Window::with_tasks_open)), SIZE);
    w.rt.window_focus(true);
    pass(&mut w, 0.3);
    assert!(w.has("tasks") && !w.has("page"));
    w
}

#[test]
fn a_change_under_the_tasks_is_not_read_and_waits_for_an_act_on_the_document() {
    let mut w = under_tasks();
    tap(&mut w, "tasks-title");
    pass(&mut w, 3.0);
    assert_eq!(unread(&w), ["a"]);
    assert!(!w.has("changes-next"), "the bar of the tasks counts no changes");
    tap(&mut w, "tasks-close");
    assert!(w.has("page") && w.has("mark-a") && w.has("changes-next"));
    pass(&mut w, 3.0);
    assert_eq!(
        unread(&w),
        ["a"],
        "the press that closed the tasks came before the words"
    );
    tap(&mut w, "md-z");
    pass(&mut w, 1.3);
    assert_eq!(unread(&w), NONE);
}

#[test]
fn a_newer_version_that_came_under_the_tasks_is_not_known_from_the_older_one() {
    let mut w = under_tasks();
    tap(&mut w, "tasks-close");
    pass(&mut w, 0.3);
    tap(&mut w, "tasks-open");
    let newest = text("one newest");
    w.host
        .set_changes(newest.clone(), changes(&text("one old"), &newest, "v2"));
    pass(&mut w, 2.0);
    w.rt.key(rune::KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    pass(&mut w, 3.0);
    assert!(w.has("page"));
    assert_eq!(unread(&w), ["a"]);
}

#[test]
fn a_change_seen_before_the_tasks_is_read_a_second_after_they_close() {
    let mut w = under_tasks();
    tap(&mut w, "tasks-close");
    pass(&mut w, 0.3);
    tap(&mut w, "tasks-open");
    pass(&mut w, 3.0);
    assert_eq!(unread(&w), ["a"], "the tasks hide it");
    tap(&mut w, "tasks-close");
    pass(&mut w, 0.8);
    assert_eq!(unread(&w), ["a"]);
    pass(&mut w, 0.5);
    assert_eq!(unread(&w), NONE);
}

#[test]
fn a_window_left_while_it_shows_the_tasks_waits_for_the_person_again() {
    let mut w = under_tasks();
    tap(&mut w, "tasks-close");
    pass(&mut w, 0.3);
    tap(&mut w, "tasks-open");
    w.rt.window_focus(false);
    pass(&mut w, 0.3);
    w.rt.window_focus(true);
    w.host.apply(Op::person(Kind::Reopen)).unwrap();
    pass(&mut w, 3.0);
    assert!(w.has("page"));
    assert_eq!(unread(&w), ["a"]);
}
