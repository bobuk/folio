//! What the person changes in the preview.

use folio_core::tasks::{Edit, Problem};
use rune::{Key, Mods};

use super::finished;

#[test]
fn a_title_and_words_are_edited_in_place() {
    let (mut w, desk) = finished();
    let id = w.id("Make a table");
    w.press(&format!("task-edit-{id}"));
    w.retype("task-title-field", "Create the table");
    w.retype("task-text-field", "One table for all notes.");
    w.press("task-save");
    let t = desk.now().tasks[0].task.clone();
    assert_eq!(
        (t.title.as_str(), t.description.as_str()),
        ("Create the table", "One table for all notes.")
    );
    assert!(w.words(&format!("task-name-{id}")).contains("Create the table"));

    w.press(&format!("task-edit-{id}"));
    w.retype("task-title-field", "Another");
    w.press("task-cancel");
    assert_eq!(
        desk.now().tasks[0].task.title,
        "Create the table",
        "cancelled words are gone"
    );
}

#[test]
fn a_task_needs_a_title_and_the_words_stay_in_the_field() {
    let (mut w, desk) = finished();
    let id = w.id("Make a table");
    w.press(&format!("task-edit-{id}"));
    w.retype("task-title-field", " ");
    w.press("task-save");
    assert!(w.has("tasks-error") && w.has("task-editor"));
    assert_eq!(desk.edits(), 0);
}

#[test]
fn words_over_a_newer_version_are_not_lost_and_go_in_with_a_second_press() {
    let (mut w, desk) = finished();
    let id = w.id("Make a table");
    w.press(&format!("task-edit-{id}"));
    w.retype("task-title-field", "Mine");
    let base = desk.now().tasks[0].task.version;
    let other = Edit::Words {
        task: desk.task(&id),
        base,
        title: "Theirs".into(),
        description: "x".into(),
    };
    folio_ui::TaskDesk::edit(&*desk, &other).unwrap();
    w.press("task-save");
    assert!(w.has("tasks-error"), "it says that the task changed");
    assert_eq!(desk.now().tasks[0].task.title, "Theirs");
    w.press("task-save");
    assert_eq!(desk.now().tasks[0].task.title, "Mine");
}

#[test]
fn words_being_written_are_kept_when_the_window_closes() {
    let (mut w, desk) = finished();
    w.press(&format!("task-edit-{}", w.id("Make a table")));
    w.retype("task-title-field", "Half a tit");
    w.cmd(Key::Command('w'));
    assert!(w.closes());
    assert_eq!(desk.now().tasks[0].task.title, "Half a tit");

    let (mut w, desk) = finished();
    w.press(&format!("task-edit-{}", w.id("Make a table")));
    w.retype("task-title-field", "By its button");
    drop(w);
    assert_eq!(desk.now().tasks[0].task.title, "By its button");
    assert_eq!(desk.created(), 0);
}

#[test]
fn decisions_and_dependencies_are_chosen_from_what_there_is() {
    let (mut w, desk) = finished();
    let (first, second) = (w.id("Make a table"), w.id("Read it first"));
    w.press(&format!("task-decide-{second}"));
    w.press("task-decision-store");
    w.press("task-decision-icon");
    assert_eq!(desk.now().task(&desk.task(&second)).unwrap().task.decisions, ["icon"]);
    assert!(!w.has("tasks-decisions"), "every decision has its task now");

    w.press(&format!("task-order-{second}"));
    w.press(&format!("task-after-{first}"));
    assert_eq!(
        desk.now().task(&desk.task(&second)).unwrap().task.depends_on,
        [desk.task(&first)]
    );
    w.press(&format!("task-after-{first}"));
    assert!(desk.now().task(&desk.task(&second)).unwrap().task.depends_on.is_empty());
}

#[test]
fn a_circle_shows_and_holds_the_creation_until_it_is_undone() {
    let (mut w, desk) = finished();
    w.go_to("dest-markdown", "TODO.md");
    assert!(!w.disabled("tasks-create"));
    let (first, last) = (w.id("Make a table"), w.id("Release"));
    w.press(&format!("task-order-{first}"));
    w.press(&format!("task-after-{last}"));
    assert!(matches!(desk.now().problems[..], [Problem::Cycle { .. }]));
    assert!(w.disabled("tasks-create") && w.has(&format!("task-problem-{first}-0")));
    w.press("tasks-create");
    assert_eq!(desk.created(), 0);
    w.press(&format!("task-after-{last}"));
    assert!(!w.disabled("tasks-create"));
}

#[test]
fn a_merge_puts_one_task_into_another_with_its_sources() {
    let (mut w, desk) = finished();
    let (first, second) = (w.id("Make a table"), w.id("Read it first"));
    w.press(&format!("task-merge-{second}"));
    w.press(&format!("task-into-{first}"));
    let p = desk.now();
    assert_eq!(w.ids().len(), 2);
    let t = &p.task(&desk.task(&first)).unwrap().task;
    assert_eq!((t.sources.len(), &t.merged[..]), (2, &[desk.task(&second)][..]));
    assert_eq!(
        p.followers(&desk.task(&first)).len(),
        1,
        "one edge from the release, not two"
    );
}

#[test]
fn a_removal_shows_the_links_it_takes_first_and_can_be_undone() {
    let (mut w, desk) = finished();
    let first = w.id("Make a table");
    w.press(&format!("task-remove-{first}"));
    assert!(w.words("task-links").contains("Release"));
    assert_eq!(desk.edits(), 0, "a question changes nothing");
    w.press("task-remove-no");
    assert!(!w.has("task-removal"));
    w.press(&format!("task-remove-{first}"));
    w.key(Key::Escape, Mods::default());
    assert!(
        !w.has("task-removal") && w.has("tasks"),
        "Esc closes the question first"
    );
    w.press(&format!("task-remove-{first}"));
    w.press("task-remove-yes");
    assert_eq!(w.ids().len(), 2);
    w.press(&format!("task-restore-{first}"));
    assert_eq!(w.ids().len(), 3);
}

#[test]
fn a_removal_is_asked_again_when_its_links_changed() {
    let (mut w, desk) = finished();
    let (first, second) = (w.id("Make a table"), w.id("Read it first"));
    w.press(&format!("task-remove-{first}"));
    let base = desk.now().task(&desk.task(&second)).unwrap().task.version;
    let after = vec![desk.task(&first)];
    let edit = Edit::After {
        task: desk.task(&second),
        base,
        after,
    };
    folio_ui::TaskDesk::edit(&*desk, &edit).unwrap();
    desk.meanwhile(|_| ());
    w.settle();
    assert!(!w.has("task-removal"));
}
