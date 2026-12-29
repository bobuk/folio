//! What the builds after 0.1.0 added next to a document: the versions of its blocks, what the
//! agent changed, the tasks, and the lock of who sends them. They move with the other files.
//! What an older window writes there again after the move is joined by its kind or kept apart.

use std::fs::{File, Metadata};
use std::os::fd::BorrowedFd;
use std::os::unix::fs::MetadataExt;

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

/// Whichever log goes on, and also when the record of the first move is gone.
#[rstest]
fn what_only_one_of_them_has_is_in_use(
    #[values(
        Service::Base,
        Service::Status,
        Service::Unfinished,
        Service::Changes,
        Service::Tasks,
        Service::History
    )]
    kind: Service,
    #[values(false, true)] own_has_it: bool,
    #[values(false, true)] own_log: bool,
    #[values(false, true)] first: bool,
) {
    let d = sandbox();
    let doc = d.doc("plan.md");
    std::fs::write(&doc, DOC).unwrap();
    settle(&doc, T);
    if first {
        std::fs::remove_file(doc.state().join("record.json")).unwrap();
    }
    let (own, old) = (Paths::own(&doc), Paths::adjacent(&doc));
    std::fs::create_dir_all(&old.dir).unwrap();
    std::fs::write(old.lock(), "").unwrap();
    // No word of the agent is in it: nothing would tell that it went.
    let text = r#"{"watcher": {"since": 1, "at": 2}, "delivered": 7}"#;
    let at = |of_own: bool| if of_own { &own } else { &old };
    std::fs::write(at(own_has_it).place(kind), text).unwrap();
    std::fs::write(at(own_log).events(), "a line of the log\n").unwrap();
    settle(&doc, LATER);
    assert_eq!(names(&d.path()), ["plan.md"]);
    assert_eq!(std::fs::read_to_string(own.place(kind)).unwrap(), text);
    assert_eq!(std::fs::read_to_string(own.events()).unwrap(), "a line of the log\n");
    assert_eq!(Record::read(&doc).divergent, Vec::<String>::new());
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
    // Not only closed: a child that another test starts now may have a copy of the descriptor.
    old.unlock().unwrap();
    drop(old);
    assert!(journal.sender().unwrap().is_some());
}

/// Copies of the descriptors this process has of `path`, as a child has them from its start until
/// its program runs: they share the lock.
fn copies(path: &Path) -> Vec<File> {
    let id = |m: Metadata| (m.dev(), m.ino());
    let file = id(std::fs::metadata(path).unwrap());
    let all = std::fs::read_dir("/dev/fd").unwrap().flatten();
    // On macOS the names there have the inode of the file and a device of their own.
    all.filter(|e| std::fs::metadata(e.path()).is_ok_and(|m| m.ino() == file.1))
        .map(|e| {
            let fd = e.file_name().to_str().unwrap().parse().unwrap();
            // SAFETY: only the sender of this test has the file open, and it lives longer than this.
            let of_the_sender = unsafe { BorrowedFd::borrow_raw(fd) };
            File::from(of_the_sender.try_clone_to_owned().unwrap())
        })
        .filter(|f| id(f.metadata().unwrap()) == file)
        .collect()
}

#[test]
fn the_right_to_send_ends_with_the_sender_and_not_with_a_copy_of_its_locks() {
    let w = world();
    let journal = Journal::of(&w.doc);
    let sender = journal.sender().unwrap().expect("nobody sends");
    let locks = [Paths::own(&w.doc), Paths::adjacent(&w.doc)].map(|p| copies(&p.sending()));
    assert_eq!(locks.each_ref().map(Vec::len), [1, 1], "one descriptor of each lock");
    assert!(journal.sender().unwrap().is_none(), "two send at once");
    drop(sender);
    let next = journal.sender().unwrap().expect("a copy keeps the right to send");
    drop(locks);
    assert!(
        journal.sender().unwrap().is_none(),
        "the end of a copy ends the right of the next"
    );
    drop(next);
    assert!(journal.sender().unwrap().is_some());
}
