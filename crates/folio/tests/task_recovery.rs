//! What comes after something went wrong: a task that failed, an answer that was lost, a folio
//! that was killed, two windows at once. No task is ever made twice, and none is called made
//! that is not there.

mod task_common;

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use folio::host::store::Step;
use folio::host::tasks::SETTLE;
use folio_core::tasks::{Edit, EditError, Refusal, TaskState};
use rstest::rstest;
use task_common::*;

/// The titles that were sent, in order.
fn titles(w: &World) -> Vec<String> {
    let title = |a: &[String]| a.iter().find_map(|a| a.strip_prefix("--title=")).unwrap().to_owned();
    w.fake.sent().iter().map(|(a, _)| title(a)).collect()
}

#[test]
fn a_failure_holds_what_follows_and_a_retry_sends_only_the_rest() {
    let w = world();
    let d = w.at(&issues());
    w.fake.will(&[Act::Make, Act::Refuse("label is not there")]);
    press(&d).unwrap();
    assert_eq!(states(&d), ["created #7", "failed", "blocked"]);
    assert_eq!(
        state(&d, TITLES[1]),
        TaskState::Failed {
            error: "label is not there".into()
        }
    );

    let again = w.desk();
    assert_eq!(
        states(&again),
        ["created #7", "failed", "blocked"],
        "a restart knows it all"
    );
    press(&again).unwrap();
    assert_eq!(states(&again), ["created #7", "created #8", "created #9"]);
    assert_eq!(titles(&w), [TITLES[0], TITLES[1], TITLES[1], TITLES[2]]);
    assert_eq!(press(&again), Err(Refusal::Nothing));
}

#[test]
fn a_failure_does_not_hold_what_does_not_follow_it() {
    let w = world();
    let d = w.at(&cm());
    w.fake.will(&[Act::Refuse("no")]);
    press(&d).unwrap();
    assert_eq!(states(&d), ["failed", "created notes#40", "blocked"]);
}

#[rstest]
#[case::cut_off(Act::Lose)]
#[case::error_without_a_name(Act::Mumble)]
fn a_lost_answer_is_found_at_the_destination(#[case] act: Act) {
    for to in [cm(), issues()] {
        let w = world();
        let d = w.at(&to);
        w.fake.will(&[act]);
        press(&d).unwrap();
        assert!(states(&d).iter().all(|s| s.starts_with("created")), "{:?}", states(&d));
        assert_eq!(w.fake.sent().len(), 3);
    }
}

#[test]
fn a_task_made_with_a_complaint_is_made_and_says_so() {
    let w = world();
    let d = w.at(&issues());
    w.fake.will(&[Act::Complain("could not add the relationship")]);
    press(&d).unwrap();
    let TaskState::Created { made, .. } = state(&d, TITLES[0]) else {
        panic!()
    };
    assert_eq!(made.warning.as_deref(), Some("could not add the relationship"));
    assert_eq!(w.fake.sent().len(), 3);
}

/// The answer is lost and the destination shows nothing: it may still come.
#[test]
fn an_end_nobody_knows_holds_the_task_until_the_destination_can_tell() {
    let w = world();
    let d = w.at(&cm());
    w.fake.will(&[Act::Vanish]);
    press(&d).unwrap();
    assert_eq!(states(&d), ["unresolved", "created notes#40", "blocked"]);

    let d = w.desk();
    w.later(SETTLE - 1);
    press(&d).unwrap();
    assert_eq!(states(&d), ["unresolved", "created notes#40", "blocked"], "too early");
    assert_eq!(w.fake.sent().len(), 2);

    w.fake.state().blind = true;
    w.later(1);
    assert!(press(&d).is_err());
    assert_eq!(w.fake.sent().len(), 2, "nothing goes again unseen");

    w.fake.state().blind = false;
    press(&d).unwrap();
    assert_eq!(states(&d), ["created notes#41", "created notes#40", "created notes#42"]);
}

#[test]
fn a_task_that_arrives_late_is_taken_and_not_made_again() {
    let w = world();
    let d = w.at(&cm());
    let body = d.preview().unwrap().outgoing[0].body.clone();
    w.fake.will(&[Act::Vanish]);
    press(&d).unwrap();
    let late = serde_json::json!({"id": 90, "code": "notes#90", "text": body});
    w.fake.state().requests.push(late);
    press(&w.desk()).unwrap();
    assert_eq!(states(&d)[0], "created notes#90");
    assert_eq!(titles(&w), TITLES);
}

#[test]
fn an_unresolved_task_is_neither_merged_nor_removed() {
    let w = world();
    let d = w.at(&cm());
    w.fake.will(&[Act::Vanish]);
    press(&d).unwrap();
    let p = d.preview().unwrap();
    let id = p.tasks[0].task.id.clone();
    let remove = Edit::Remove {
        links: p.followers(&id),
        task: id.clone(),
    };
    assert_eq!(d.edit(&remove), Err(EditError::Sent(id)));
}

/// folio ends at each write of the record in turn; whatever was made is found again.
#[rstest]
fn a_kill_at_any_write_makes_no_task_twice(
    #[values(0, 1, 2, 3, 4, 5, 6)] at: usize,
    #[values(Step::Half, Step::Synced)] step: Step,
) {
    let w = world();
    w.at(&issues());
    let writes = Arc::new(AtomicUsize::new(0));
    let dying = w.desk().with_fault(Arc::new(move |s| {
        let hit = s == step && writes.fetch_add(1, Ordering::SeqCst) >= at;
        if hit { Err(io::Error::other("killed")) } else { Ok(()) }
    }));
    let _ = press(&dying);
    drop(dying);

    let d = w.desk();
    assert!(
        !states(&d).contains(&"sending".to_owned()),
        "nobody sends now: {:?}",
        states(&d)
    );
    w.later(SETTLE);
    let _ = press(&d);
    assert_eq!(states(&d), ["created #7", "created #8", "created #9"]);
    let bodies: Vec<_> = w.fake.state().issues.iter().map(|i| i["body"].clone()).collect();
    assert_eq!(bodies.len(), 3, "a task was made twice");
}

#[test]
fn a_send_is_written_down_before_it_starts() {
    let w = world();
    let d = w.at(&cm());
    let seen: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
    let (other, all) = (w.desk(), seen.clone());
    w.fake.state().hook = Some(Arc::new(move || all.lock().unwrap().push(states(&other))));
    press(&d).unwrap();
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen[0], ["sending", "new", "new"], "another window sees it on its way");
    assert_eq!(seen[2], ["created notes#40", "created notes#41", "sending"]);
}

#[test]
fn two_windows_make_each_task_once() {
    let w = world();
    let d = w.at(&cm());
    let seen = approve(&d.preview().unwrap(), true);
    let second: Arc<Mutex<Vec<Result<(), Refusal>>>> = Arc::default();
    let (other, all, same) = (w.desk(), second.clone(), seen.clone());
    // The other window presses while the first one sends.
    w.fake.state().hook = Some(Arc::new(move || all.lock().unwrap().push(other.create(&same))));
    d.create(&seen).unwrap();
    assert_eq!(*second.lock().unwrap(), vec![Err(Refusal::Busy); 3]);
    w.fake.state().hook = None;
    assert_eq!(w.desk().create(&seen), Err(Refusal::Changed), "and right after it");
    assert_eq!(titles(&w), TITLES);
}

#[test]
fn many_windows_at_once_make_each_task_once() {
    let w = world();
    let seen = approve(&w.at(&todo()).preview().unwrap(), false);
    std::thread::scope(|s| {
        for _ in 0..8 {
            let (d, seen) = (w.desk(), &seen);
            s.spawn(move || d.create(seen));
        }
    });
    assert_eq!(w.read("TODO.md").matches("<!-- folio-task: ").count(), 3);
}

#[test]
fn an_edit_after_the_creation_is_shown_and_not_sent() {
    let w = world();
    let d = w.at(&cm());
    press(&d).unwrap();
    retitle(&d, "Release", "Publish");
    assert!(matches!(state(&d, "Publish"), TaskState::Created { changed: true, .. }));
    assert_eq!(press(&d), Err(Refusal::Nothing));
    assert_eq!(w.fake.sent().len(), 3);
}

#[test]
fn a_merge_after_a_failure_keeps_what_is_made() {
    let w = world();
    let d = w.at(&cm());
    w.fake.will(&[Act::Refuse("no"), Act::Refuse("no")]);
    press(&d).unwrap();
    let p = d.preview().unwrap();
    let (into, from) = (p.tasks[0].task.id.clone(), p.tasks[1].task.id.clone());
    d.edit(&Edit::Merge { into, from }).unwrap();
    press(&d).unwrap();
    let marks = w.fake.state().requests[0]["text"].as_str().unwrap().to_owned();
    for t in &p.tasks[..2] {
        assert!(marks.contains(&format!("{}/{}", p.document, t.task.id)), "{marks}");
    }
    assert_eq!(states(&w.desk()), ["created notes#40", "created notes#41"]);
}

#[test]
fn a_destination_knows_its_tasks_when_the_record_is_lost() {
    for to in [cm(), issues(), todo()] {
        let w = world();
        press(&w.at(&to)).unwrap();
        let (sent, text) = (w.fake.sent().len(), w.read("TODO.md"));
        std::fs::remove_file(w.path().join(".folio/plan.md.tasks.json")).unwrap();
        let d = w.at(&to);
        press(&d).unwrap();
        assert!(states(&d).iter().all(|s| s.starts_with("created")));
        assert_eq!((w.fake.sent().len(), w.read("TODO.md")), (sent, text));
    }
}

#[test]
fn another_destination_is_another_creation() {
    let w = world();
    press(&w.at(&cm())).unwrap();
    let d = w.at(&todo());
    assert_eq!(states(&d), ["new", "new", "new"]);
    press(&d).unwrap();
    assert_eq!(
        states(&w.at(&cm())),
        ["created notes#40", "created notes#41", "created notes#42"]
    );
}

#[rstest]
#[case::damaged("{\"folio_tasks\": 1, ")]
#[case::newer("{\"folio_tasks\": 2, \"document\": \"x\", \"edits\": {}}")]
#[case::unknown_part("{\"folio_tasks\": 1, \"document\": \"x\", \"edits\": {}, \"more\": 1}")]
fn a_record_folio_cannot_read_stays_as_it_is_and_nothing_is_sent(#[case] text: &str) {
    let w = world();
    let seen = approve(&w.at(&cm()).preview().unwrap(), true);
    let record = w.path().join(".folio/plan.md.tasks.json");
    std::fs::write(&record, text).unwrap();
    let d = w.desk();
    assert!(d.preview().is_err() && d.create(&seen).is_err() && d.choose(&cm()).is_err());
    assert_eq!(std::fs::read_to_string(&record).unwrap(), text);
    assert!(w.fake.sent().is_empty());
}

#[test]
fn what_a_document_that_opened_again_has_made_is_still_known() {
    let w = world();
    let d = w.at(&cm());
    press(&d).unwrap();
    let open = PLAN.replace("state: done\ndone_at: 1000", "state: open");
    std::fs::write(w.file(), open).unwrap();
    assert!(
        d.preview().is_err() && d.check().is_err(),
        "an open document has no tasks"
    );
    std::fs::write(
        w.file(),
        PLAN.replace("1000", "2000").replace("Offline notes", "New title"),
    )
    .unwrap();
    assert_eq!(states(&d), ["created notes#40", "created notes#41", "created notes#42"]);
    assert_eq!(press(&d), Err(Refusal::Nothing));
}
