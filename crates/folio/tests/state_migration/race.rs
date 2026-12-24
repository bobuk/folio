//! An older folio that writes at the very moment of the move, and a move that is broken off
//! when one of two sets was already kept aside.

use std::cell::RefCell;
use std::fs::File;

use super::*;

thread_local! {
    /// The document an older folio writes while this thread looks at the processes.
    static WRITTEN: RefCell<Option<DocFile>> = const { RefCell::new(None) };
}

/// The older folio takes its lock when it is free, writes, and has ended before the list of
/// processes is made.
fn writes_and_ends() -> Result<Vec<host::processes::Process>, String> {
    if let Some(doc) = WRITTEN.take() {
        let lock = File::open(Files::of(&doc).lock()).unwrap();
        if lock.try_lock().is_ok() {
            drop(lock);
            Files::of(&doc).write(ask("goal", "just now?"), host::now());
        }
    }
    Ok(Vec::new())
}

/// The document after its move, with the lock file of an older folio that began again.
fn began_again() -> World {
    let w = world();
    settle(&w.doc, LATER);
    std::fs::create_dir_all(w.old.at("x").parent().unwrap()).unwrap();
    std::fs::write(w.old.lock(), "").unwrap();
    w
}

#[test]
fn no_older_folio_writes_between_the_look_and_the_move() {
    let w = began_again();
    let home = w.d.home().with_processes(writes_and_ends);
    let doc = home.doc(&w.doc).unwrap();
    let text = std::fs::read(&w.doc).unwrap();
    WRITTEN.set(Some(w.doc.clone()));
    settle(&doc, host::now());
    assert!(WRITTEN.take().is_none(), "nobody looked at the processes");
    assert!(std::fs::read(&w.doc).unwrap() == text, "it wrote after the look");
    assert_eq!(names(&w.d.path()), ["plan.md"]);
    assert_eq!(ids(&events::of(&w.doc)), [1, 2]);
}

/// Somebody waits for the lock of this file.
#[cfg(target_os = "linux")]
fn waited_for(file: &File) -> bool {
    use std::os::unix::fs::MetadataExt;
    let inode = format!(":{} ", file.metadata().unwrap().ino());
    let locks = std::fs::read_to_string("/proc/locks").unwrap();
    locks.lines().any(|l| l.contains("->") && l.contains(&inode))
}

#[cfg(target_os = "linux")]
#[test]
fn what_an_older_folio_writes_while_the_move_waits_for_its_lock_stays_for_two_minutes() {
    let w = began_again();
    let lock = File::options().write(true).open(w.old.lock()).unwrap();
    lock.lock().unwrap();
    let doc = w.doc.clone();
    let writer = std::thread::spawn(move || settle(&doc, host::now()));
    while !waited_for(&lock) {
        assert!(!writer.is_finished(), "it did not wait for the lock");
        std::thread::yield_now();
    }
    std::fs::write(w.old.at("status.json"), r#"{"delivered": 1}"#).unwrap();
    drop(lock);
    assert!(!writer.join().unwrap().is_adjacent());
    assert!(
        w.old.at("status.json").exists(),
        "taken from an agent between two waits"
    );
    let why = &store::notes(&w.doc, host::now()).unwrap()[0];
    assert!(why.contains("less than two minutes ago"), "{why}");
    settle(&w.doc, host::now() + 500);
    assert_eq!(names(&w.d.path()), ["plan.md"]);
    assert_eq!(status::of(&w.doc).delivered, Some(2), "the own status is lost");
}

#[test]
fn a_lock_that_cannot_be_taken_is_a_reason_the_person_hears() {
    let w = began_again();
    std::fs::write(w.old.at("status.json"), r#"{"delivered": 1}"#).unwrap();
    std::fs::remove_file(w.old.lock()).unwrap();
    std::fs::create_dir(w.old.lock()).unwrap();
    assert!(!settle(&w.doc, host::now() + 500).is_adjacent());
    let why = &store::notes(&w.doc, host::now() + 500).unwrap()[0];
    assert!(why.contains("their lock cannot be taken"), "{why}");
    assert!(w.old.at("status.json").exists());
}

/// The old log goes on from the own one, so the own status gives way to the old one. The move
/// ends before the switch: with the own files `written`, or before that.
#[cfg(target_os = "linux")]
#[rstest]
#[case::words(r#"{"acked": {"t0002.1": 5}}"#)]
#[case::the_agent_the_person_called(r#"{"owner": {"run": "r1", "since": 5}}"#)]
fn a_status_kept_aside_is_told_of_once_when_the_move_was_broken_off(
    #[case] own: &str,
    #[values(false, true)] written: bool,
) {
    let w = world();
    let was = left(&w.old);
    settle(&w.doc, LATER);
    let paths = Paths::own(&w.doc);
    std::fs::write(paths.status(), own).unwrap();
    let log = std::fs::read(paths.events()).unwrap();
    restore(&w.old, &was);
    assert_eq!(w.old.write(ask("steps", "how long?"), LATER), [3]);
    // It is another one at each read, as if somebody wrote it with no lock.
    let restless = Paths::adjacent(&w.doc).tasks();
    std::os::unix::fs::symlink("/proc/sys/kernel/random/uuid", &restless).unwrap();
    settle(&w.doc, LATER + 200);
    let why = Record::read(&w.doc).why.unwrap();
    assert!(why.contains("without their lock"), "{why}");
    std::fs::remove_file(restless).unwrap();
    std::fs::remove_file(paths.tasks()).unwrap();
    if !written {
        std::fs::write(paths.status(), own).unwrap();
        std::fs::write(paths.events(), log).unwrap();
    }

    settle(&w.doc, LATER + 300);
    assert_eq!(names(&w.d.path()), ["plan.md"]);
    assert_eq!(ids(&events::of(&w.doc)), [1, 2, 3]);
    assert_eq!(status::of(&w.doc).delivered, Some(2));
    let kept = Record::read(&w.doc).kept(&w.doc);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(std::fs::read_to_string(kept[0].join("status.json")).unwrap(), own);
    let said = store::notes(&w.doc, LATER + 301).unwrap();
    assert!(said[0].contains(kept[0].to_str().unwrap()), "{said:?}");
}
