//! What the builds after 0.1.0 added next to a document: the versions of its blocks, what the
//! agent changed, the tasks, and the lock of who sends them. They move with the other files.
//! What an older window writes there again after the move is joined by its kind or kept apart.

use std::fs::File;

use folio::host::store::Service;
use folio::host::tasks::journal::Journal;

use super::*;

/// The world with `text` in a file of this kind next to the document, moved into folio's own
/// folder. Then folio went on to `own`, and an older window to `old`; `None` changes nothing.
fn apart(kind: Service, text: Option<&str>, own: Option<&str>, old: Option<&str>) -> World {
    let w = world();
    let there = Paths::adjacent(&w.doc);
    if let Some(text) = text {
        std::fs::write(there.place(kind), text).unwrap();
    }
    settle(&w.doc, LATER);
    if let Some(own) = own {
        std::fs::write(Paths::own(&w.doc).place(kind), own).unwrap();
    }
    std::fs::create_dir_all(&there.dir).unwrap();
    std::fs::write(there.lock(), "").unwrap();
    if let Some(old) = old.or(text) {
        std::fs::write(there.place(kind), old).unwrap();
    }
    settle(&w.doc, LATER + 200);
    assert_eq!(names(&w.d.path()), ["plan.md"]);
    w
}

/// The text in use, and the one that was kept aside.
fn kept(w: &World, kind: Service) -> (String, Option<String>) {
    let dirs = Record::read(&w.doc).kept(&w.doc);
    assert!(dirs.len() < 2, "{dirs:?}");
    let aside = dirs
        .first()
        .map(|d| std::fs::read_to_string(d.join(kind.name())).unwrap());
    let used = std::fs::read_to_string(Paths::of(&w.doc).place(kind)).unwrap();
    (used, aside)
}

#[rstest]
#[case::nobody_went_on("1", "1", "1", None)]
#[case::the_old_window_went_on("1", "1 2", "1 2", None)]
#[case::folio_went_on("1 2", "1", "1 2", None)]
#[case::both_went_on("1 2", "1 3", "1 2", Some("1 3"))]
fn the_versions_that_go_on_from_the_others_are_in_use(
    #[case] own: &str,
    #[case] old: &str,
    #[case] used: &str,
    #[case] aside: Option<&str>,
) {
    let w = apart(Service::History, Some("1"), Some(own), Some(old));
    assert_eq!(kept(&w, Service::History), (used.into(), aside.map(String::from)));
}

#[rstest]
#[case::nobody_changed_it("moved", "moved", "moved", None)]
#[case::the_old_window_changed_it("moved", "old", "old", None)]
#[case::folio_changed_it("own", "moved", "own", None)]
#[case::both_changed_it("own", "old", "own", Some("old"))]
fn two_records_of_changes_or_of_tasks_are_not_mixed(
    #[values(Service::Changes, Service::Tasks)] kind: Service,
    #[case] own: &str,
    #[case] old: &str,
    #[case] used: &str,
    #[case] aside: Option<&str>,
) {
    let w = apart(kind, Some("moved"), Some(own), Some(old));
    assert_eq!(kept(&w, kind), (used.into(), aside.map(String::from)));
    let said = store::notes(&w.doc, LATER + 201).unwrap();
    assert_eq!(said.len(), usize::from(aside.is_some()), "{said:?}");
}

#[rstest]
#[case::the_old_window(None, Some("only here"))]
#[case::folio(Some("only here"), None)]
fn what_only_one_of_them_has_is_in_use(
    #[values(Service::History, Service::Changes, Service::Tasks)] kind: Service,
    #[case] own: Option<&str>,
    #[case] old: Option<&str>,
) {
    let w = apart(kind, None, own, old);
    assert_eq!(kept(&w, kind), ("only here".into(), None));
}

/// The tasks go out while the old files are in use, and these move before the last one is sent.
#[test]
fn who_sends_the_tasks_keeps_the_right_through_the_move() {
    let w = world();
    let (journal, old) = (Journal::of(&w.doc), Paths::adjacent(&w.doc));
    let sender = journal.sender().unwrap().expect("nobody sends");
    let held = File::open(old.sending()).unwrap();
    assert!(
        held.try_lock().is_err(),
        "an old window does not see that somebody sends"
    );
    drop(held);
    // Far on from the clock of the files.
    settle(&w.doc, host::now() + 500);
    assert_eq!(names(&w.d.path()), ["plan.md"], "the lock stayed");
    assert!(journal.sender().unwrap().is_none(), "two send at once");
    drop(sender);
    assert!(journal.sender().unwrap().is_some());
    assert_eq!(names(&w.d.path()), ["plan.md"]);
}

#[test]
fn nobody_sends_beside_an_old_window_that_does() {
    let w = world();
    let journal = Journal::of(&w.doc);
    let old = File::create(Paths::adjacent(&w.doc).sending()).unwrap();
    old.lock().unwrap();
    assert!(journal.sender().unwrap().is_none());
    drop(old);
    assert!(journal.sender().unwrap().is_some());
}
