//! The destination and the creation: only the person's press on the words they see starts one.

use folio_core::tasks::send::SentState;
use folio_core::tasks::{Destination, Relations, Report, Unavailable, Visibility};
use folio_ui::TaskWork;
use rstest::rstest;
use rune::{Key, Mods};

use super::desk::made;
use super::finished;

#[test]
fn nothing_can_be_created_before_a_destination_is_there() {
    let (mut w, desk) = finished();
    assert!(w.disabled("tasks-create"));
    w.press("dest-cm");
    assert!(w.disabled("tasks-create") && w.has("dest-why"), "no project yet");
    w.press("dest-project-notes");
    assert!(!w.disabled("tasks-create"));
    assert_eq!(desk.created(), 0, "to choose a place creates nothing");
}

#[test]
fn a_destination_that_is_not_there_says_why_and_leaves_the_others() {
    let (mut w, desk) = finished();
    desk.finds(|d| match d {
        Destination::Cm { .. } => Report::not(Unavailable::Old("cm request new --json".into())),
        Destination::GitHub { .. } => Report::not(Unavailable::Missing("gh".into())),
        Destination::Markdown { .. } => Report::ready(Relations::Text),
    });
    w.press("dest-cm");
    assert!(w.words("dest-why").contains("cm request new --json"));
    w.press("dest-github");
    assert!(w.words("dest-why").contains("gh"));
    w.go_to("dest-markdown", "TODO.md");
    assert!(!w.has("dest-why") && !w.disabled("tasks-create"));
}

#[test]
fn a_private_place_takes_the_press_with_the_words_on_the_page() {
    let (mut w, desk) = finished();
    w.go_to("dest-github", "acme/notes");
    assert!(
        w.words("dest-relations")
            .contains(super::common::text_of("dest_text_command"))
    );
    let words = desk.now().words;
    w.press("tasks-create");
    let a = desk.approval();
    assert_eq!((desk.created(), a.words, a.publish), (1, words, false));
}

#[rstest]
#[case("acme/open", "publish_public")]
#[case("acme/odd", "publish_unknown")]
fn others_may_read_only_what_the_person_confirmed_word_by_word(#[case] place: &str, #[case] why: &'static str) {
    let (mut w, desk) = finished();
    w.go_to("dest-github", place);
    w.press("tasks-create");
    assert_eq!(desk.created(), 0, "the first press only asks");
    assert!(w.words("confirm-place").contains(place));
    assert!(w.words("confirm-why").contains(super::common::text_of(why)));
    for o in desk.now().outgoing {
        assert_eq!(w.words(&format!("out-title-{}", o.task)), o.title);
        assert_eq!(w.words(&format!("out-body-{}", o.task)), o.body, "to the letter");
    }
    w.press("tasks-cancel");
    assert!(!w.has("tasks-confirm") && w.has("tasks-list"));
    w.press("tasks-create");
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("tasks-confirm") && w.has("tasks"));
    assert_eq!(desk.created(), 0, "to cancel sends nothing");
    w.press("tasks-create");
    w.press("tasks-publish");
    let a = desk.approval();
    assert_eq!((desk.created(), a.publish), (1, true));
    assert_eq!(a.words, desk.now().words);
}

#[rstest]
#[case::place("place")]
#[case::readers("readers")]
#[case::choice("choice")]
#[case::words("words")]
fn a_confirmation_ends_when_anything_in_it_changes(#[case] what: &str) {
    let (mut w, desk) = finished();
    w.go_to("dest-github", "acme/open");
    w.press("tasks-create");
    assert!(w.has("tasks-confirm"));
    let doc = w.host.document();
    let first = desk.now().tasks[0].task.clone();
    let what = what.to_owned();
    desk.meanwhile(|r| {
        let edit = match what.as_str() {
            "place" => {
                r.destination = Some(Destination::GitHub {
                    repository: "acme/else".into(),
                });
                return;
            }
            "readers" => {
                r.report.as_mut().unwrap().visibility = Some(Visibility::Unknown);
                return;
            }
            "choice" => folio_core::tasks::Edit::Select {
                task: first.id,
                selected: false,
            },
            _ => folio_core::tasks::Edit::Words {
                task: first.id,
                base: first.version,
                title: "Another".into(),
                description: "words".into(),
            },
        };
        r.edits = r.edits.with(&doc, &edit, |_| false).unwrap();
    });
    w.settle();
    assert!(!w.has("tasks-confirm") && !w.has("tasks-publish"));
    assert_eq!(desk.created(), 0);
}

#[test]
fn no_key_creates_anything() {
    let (mut w, desk) = finished();
    w.go_to("dest-github", "acme/open");
    for confirm in [false, true] {
        if confirm {
            w.press("tasks-create");
        }
        w.cmd(Key::Command('d'));
        w.cmd(Key::Enter);
    }
    assert!(w.has("tasks-confirm"));
    assert_eq!(desk.created(), 0);
}

#[test]
fn a_second_press_waits_for_the_first_creation() {
    let (mut w, desk) = finished();
    w.go_to("dest-markdown", "TODO.md");
    desk.working(Some(TaskWork::Sending));
    w.settle();
    assert!(w.disabled("tasks-create"));
    w.press("tasks-create");
    assert_eq!(desk.created(), 0);
}

#[test]
fn what_came_of_each_task_is_on_its_card_and_only_the_rest_goes_again() {
    let (mut w, desk) = finished();
    w.go_to("dest-cm", "notes");
    desk.ends("Make a table", made("7"));
    let error = "no network".to_owned();
    desk.ends("Read it first", SentState::Failed { error });
    w.settle();
    let (first, second, last) = (w.id("Make a table"), w.id("Read it first"), w.id("Release"));
    assert!(w.words(&format!("task-link-{first}")).contains("#7"));
    assert!(w.words(&format!("task-state-{second}")).contains("no network"));
    assert!(
        w.words(&format!("task-state-{last}")).contains("Read it first"),
        "it waits"
    );
    assert!(!w.has(&format!("task-remove-{first}")), "what is there stays");
    assert_eq!(desk.now().outgoing.len(), 2);

    desk.ends("Read it first", SentState::Sending { error: None });
    w.settle();
    let state = w.words(&format!("task-state-{second}"));
    let unsure = super::common::text_of("state_unresolved").split(" (").next().unwrap();
    assert!(state.contains(unsure), "{state}");
}

#[test]
fn the_address_of_the_document_is_asked_for_and_checked() {
    let (mut w, desk) = finished();
    assert!(
        w.words("tasks-link-now")
            .contains(super::common::text_of("tasks_no_link"))
    );
    w.press("tasks-link-open");
    w.retype("tasks-link-field", "file:///home/someone/plan.md");
    w.press("tasks-link-save");
    assert!(w.has("tasks-error") && desk.now().link.is_none());
    w.retype("tasks-link-field", "https://docs.example/plan");
    w.press("tasks-link-save");
    assert!(w.words("tasks-link-now").contains("https://docs.example/plan"));
    let body = &desk.now().outgoing[0].body;
    assert!(body.contains("(<https://docs.example/plan>), `#steps`"), "{body}");
}
