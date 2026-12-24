//! What goes to a destination and how: the arguments and the words of `cm` and `gh`, what a
//! destination cannot do, who may read it, and the Markdown file. The commands are fakes.

mod common;
mod task_common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use folio_core::tasks::{Destination, Edit, Refusal, Relations, TaskState, Unavailable, Visibility};
use rstest::rstest;
use serde_json::json;
use task_common::*;

fn report(w: &World, to: &Destination) -> folio_core::tasks::Report {
    w.at(to).preview().unwrap().report.unwrap()
}

#[test]
fn cm_gets_a_request_for_each_task_after_those_before_it() {
    let w = world();
    let d = w.at(&cm());
    let out = d.preview().unwrap().outgoing;
    press(&d).unwrap();
    let sent = w.fake.sent();
    assert_eq!(sent.len(), 3);
    assert_eq!(
        sent[0].0,
        [
            "request",
            "new",
            "--json",
            "--title=Make a table",
            "--file=-",
            "--",
            "notes"
        ]
    );
    assert_eq!(
        sent[2].0,
        [
            "request",
            "new",
            "--json",
            "--title=Release",
            "--file=-",
            "--after=40",
            "--after=41",
            "--",
            "notes"
        ]
    );
    for (o, (_, body)) in out.iter().zip(&sent) {
        assert_eq!(&o.body, body, "what goes out is what the person saw");
    }
    assert!(!sent[2].1.contains("**After**"), "a relationship is not told twice");
    assert_eq!(states(&d), ["created notes#40", "created notes#41", "created notes#42"]);
}

#[test]
fn github_gets_an_issue_for_each_task_with_the_ones_that_block_it() {
    let w = world();
    let d = w.at(&issues());
    press(&d).unwrap();
    let sent = w.fake.sent();
    assert_eq!(
        sent[2].0,
        [
            "issue",
            "create",
            "-R",
            "acme/notes",
            "--title=Release",
            "--body-file=-",
            "--blocked-by=7",
            "--blocked-by=8"
        ]
    );
    let TaskState::Created { made, .. } = state(&d, "Release") else {
        panic!()
    };
    assert_eq!(made.link.as_deref(), Some("https://github.com/acme/notes/issues/9"));
}

#[test]
fn tasks_are_made_in_the_order_of_their_dependencies() {
    let w = world();
    let d = w.at(&cm());
    let p = d.preview().unwrap();
    let id = |n: usize| p.tasks[n].task.id.clone();
    // The release first: the first step waits for it.
    for (task, after) in [(2, vec![]), (0, vec![id(2)])] {
        let t = &p.tasks[task].task;
        d.edit(&Edit::After {
            task: t.id.clone(),
            base: t.version,
            after,
        })
        .unwrap();
    }
    press(&d).unwrap();
    let titles: Vec<String> = w.fake.sent().iter().map(|(a, _)| a[3].clone()).collect();
    assert_eq!(
        titles,
        ["--title=Read it first", "--title=Release", "--title=Make a table"]
    );
}

#[test]
fn a_relationship_a_destination_cannot_hold_is_in_the_words() {
    let old_gh = |w: &World| w.fake.state().gh_help = "--title --body-file --blocked-by-label".into();
    let old_cm = |w: &World| w.fake.state().cm_help = "--title --file --json".into();
    let no_field = |w: &World| w.fake.state().blocked = false;
    type Case<'a> = (Destination, &'a dyn Fn(&World), Relations);
    let cases: [Case; 3] = [
        (issues(), &old_gh, Relations::TextOldCommand),
        (issues(), &no_field, Relations::TextRepository),
        (cm(), &old_cm, Relations::TextOldCommand),
    ];
    for (to, set, relations) in cases {
        let w = world();
        set(&w);
        let d = w.at(&to);
        assert_eq!(d.preview().unwrap().report.unwrap().relations, relations);
        press(&d).unwrap();
        let (args, body) = w.fake.sent().pop().unwrap();
        assert!(
            !args
                .iter()
                .any(|a| a.starts_with("--after") || a.starts_with("--blocked"))
        );
        assert!(body.contains("**After**\n\n- Make a table\n- Read it first"), "{body}");
        assert_eq!(w.fake.sent().len(), 3, "the tasks are made all the same");
    }
}

#[test]
fn what_is_not_there_is_said_before_a_creation_and_leaves_the_other_places() {
    let w = world();
    w.fake.state().cm_help = "--title --file".into();
    let why = |to| report(&w, &to).unavailable;
    assert_eq!(why(cm()), Some(Unavailable::Old("cm request new --json".into())));
    let d = w.desk();
    assert_eq!(
        press(&w.at(&cm())),
        Err(Refusal::Unavailable(Unavailable::Old("cm request new --json".into())))
    );
    w.fake.state().cm_help = "--json".into();
    let project = |p: &str| Destination::Cm { project: p.into() };
    assert_eq!(why(project("none")), Some(Unavailable::Project("none".into())));
    assert_eq!(
        report(&w, &project("")).choices,
        ["notes", "other"],
        "the ones there are"
    );
    w.fake.state().missing = true;
    assert_eq!(why(cm()), Some(Unavailable::Missing("cm".into())));
    assert_eq!(why(issues()), Some(Unavailable::Missing("gh".into())));
    assert_eq!(why(todo()), None);
    assert!(w.fake.sent().is_empty());
    press(&d).unwrap();
    assert!(w.read("TODO.md").contains("**Make a table**"));
}

#[rstest]
#[case::renamed(json!({"nameWithOwner": "acme/journal", "visibility": "PRIVATE"}))]
#[case::no_issues(json!({"nameWithOwner": "acme/notes", "visibility": "PRIVATE", "hasIssuesEnabled": false}))]
#[case::none(json!("Could not resolve to a Repository"))]
fn a_repository_that_takes_no_issues_is_refused(#[case] repo: serde_json::Value) {
    let w = world();
    w.fake.state().repo = repo;
    assert!(matches!(
        report(&w, &issues()).unavailable,
        Some(Unavailable::Repository(_))
    ));
}

#[rstest]
#[case("--web")]
#[case("acme")]
#[case("acme/../notes")]
#[case("acme/no tes")]
fn a_name_that_is_no_repository_never_reaches_gh(#[case] name: &str) {
    let w = world();
    let to = Destination::GitHub {
        repository: name.into(),
    };
    assert!(matches!(report(&w, &to).unavailable, Some(Unavailable::Repository(_))));
    let s = w.fake.state();
    assert!(!s.calls.iter().any(|(_, a, _)| a.contains(&name.to_owned())));
}

#[rstest]
#[case::public(json!("PUBLIC"), Visibility::Public)]
#[case::unknown(json!(null), Visibility::Unknown)]
#[case::new_word(json!("FRIENDS"), Visibility::Unknown)]
fn words_others_may_read_go_only_with_a_confirmation(#[case] says: serde_json::Value, #[case] who: Visibility) {
    let w = world();
    w.fake.state().repo["visibility"] = says;
    let d = w.at(&issues());
    let p = d.preview().unwrap();
    assert_eq!(p.report.as_ref().unwrap().visibility, Some(who));
    assert_eq!(press(&d), Err(Refusal::Unconfirmed));
    assert!(w.fake.sent().is_empty());
    d.create(&approve(&p, true)).unwrap();
    assert_eq!(w.fake.sent().len(), 3);
}

#[test]
fn a_confirmation_holds_for_the_words_the_place_and_the_readers_it_was_given_for() {
    let w = world();
    let d = w.at(&issues());
    let seen = approve(&d.preview().unwrap(), true);

    w.fake.state().repo["visibility"] = json!("PUBLIC");
    assert_eq!(
        d.create(&seen),
        Err(Refusal::Changed),
        "it became public after the look"
    );
    w.fake.state().repo["visibility"] = json!("PRIVATE");
    d.check().unwrap();

    let first = d.preview().unwrap().tasks[0].task.id.clone();
    let select = |selected| Edit::Select {
        task: first.clone(),
        selected,
    };
    d.edit(&select(false)).unwrap();
    assert_eq!(d.create(&seen), Err(Refusal::Changed), "another choice");
    d.edit(&select(true)).unwrap();
    retitle(&d, "Release", "Publish");
    assert_eq!(d.create(&seen), Err(Refusal::Changed), "other words");
    w.at(&todo());
    assert_eq!(d.create(&seen), Err(Refusal::Changed), "another place");
    assert!(w.fake.sent().is_empty() && w.read("TODO.md").is_empty());
}

#[test]
fn a_circle_or_a_task_left_out_before_another_holds_the_creation() {
    let w = world();
    let d = w.at(&cm());
    let p = d.preview().unwrap();
    d.edit(&Edit::Select {
        task: p.tasks[0].task.id.clone(),
        selected: false,
    })
    .unwrap();
    assert_eq!(press(&d), Err(Refusal::Problems));
    let t = &p.tasks[0].task;
    d.edit(&Edit::After {
        task: t.id.clone(),
        base: t.version,
        after: vec![p.tasks[2].task.id.clone()],
    })
    .unwrap();
    assert_eq!(press(&d), Err(Refusal::Problems));
    assert!(w.fake.sent().is_empty());
}

#[test]
fn no_path_of_this_computer_goes_out() {
    let w = world();
    let here = w.path().canonicalize().unwrap();
    let plan = PLAN.replace(
        "Make a table.",
        &format!(
            "Make a table in {}/src/db.rs, not in /home/someone/old.rs.",
            here.display()
        ),
    );
    std::fs::write(w.file(), plan).unwrap();
    let d = w.at(&cm());
    press(&d).unwrap();
    let all = format!("{:?}", w.fake.sent());
    assert!(all.contains("src/db.rs"), "a path in the project is relative: {all}");
    for private in [here.to_str().unwrap(), w.path().to_str().unwrap(), "/home/someone"] {
        assert!(!all.contains(private), "{private} in {all}");
    }
}

#[rstest]
#[case(cm())]
#[case(issues())]
#[case(todo())]
fn a_path_in_the_title_of_the_document_goes_to_no_destination(#[case] to: Destination) {
    let w = world();
    let here = w.path().canonicalize().unwrap();
    let title = format!("title: Move {}/notes.md to /home/someone/old.md", here.display());
    std::fs::write(w.file(), PLAN.replace("title: Offline notes", &title)).unwrap();
    press(&w.at(&to)).unwrap();
    let all = format!("{:?}{}", w.fake.sent(), w.read("TODO.md"));
    assert!(all.contains("Source: Move notes.md to …/old.md, `#steps`"), "{all}");
    if to == todo() {
        assert!(all.starts_with("[]## Move notes.md to …/old.md\n"), "{all}");
    }
    for private in [here.to_str().unwrap(), w.path().to_str().unwrap(), "/home/someone"] {
        assert!(!all.contains(private), "{private} in {all}");
    }
}

#[test]
fn a_markdown_file_keeps_every_other_byte() {
    let w = world();
    let mine = "# Mine\r\n\r\n* [ ] odd   spaces  \r\n\r\n<!-- a note -->\r\nno newline at the end";
    std::fs::write(w.path().join("TODO.md"), mine).unwrap();
    let d = w.at(&todo());
    press(&d).unwrap();
    let text = w.read("TODO.md");
    let rest = text.strip_prefix(mine).expect("the person's text changed");
    let at = |t: &str| rest.find(&format!("- [ ] **{t}**")).unwrap();
    assert!(at(TITLES[0]) < at(TITLES[1]) && at(TITLES[1]) < at(TITLES[2]));
    assert!(rest.contains("## Offline notes") && rest.contains("  Source: Offline notes, `#release`"));
    assert!(
        rest.contains("  **After**\r\n\r\n  - Make a table\r\n  - Read it first"),
        "{rest}"
    );
}

#[test]
fn a_task_added_later_joins_the_list_that_is_there() {
    let w = world();
    let d = w.at(&todo());
    press(&d).unwrap();
    let before = w.read("TODO.md");
    let ticked = before.replacen("- [ ]", "- [x]", 1) + "\n## Below\n\nMine.\n";
    std::fs::write(w.path().join("TODO.md"), &ticked).unwrap();
    std::fs::write(
        w.file(),
        PLAN.replace("2. Read it first.", "2. Read it first.\n3. Write it back."),
    )
    .unwrap();
    press(&d).unwrap();
    let after = w.read("TODO.md");
    assert_eq!(after.matches("<!-- folio-task: ").count(), 4);
    let at = after.find("\n- [ ] **Write it back**").unwrap();
    assert!(ticked.starts_with(&after[..at]) && after.ends_with("\n## Below\n\nMine.\n"));
}

#[rstest]
#[case("notes.txt", "file_kind")]
#[case("plan.md", "file_itself")]
#[case("gone/TODO.md", "file_folder")]
#[case("other.md", "file_folio")]
fn a_file_that_is_not_for_tasks_says_why(#[case] name: &str, #[case] why: &str) {
    let w = world();
    std::fs::write(w.path().join("other.md"), PLAN).unwrap();
    let to = Destination::Markdown { file: name.into() };
    assert_eq!(report(&w, &to).unavailable, Some(Unavailable::File(why.into())));
}

#[test]
fn to_look_to_choose_and_to_edit_create_nothing() {
    let w = world();
    for to in [cm(), issues(), todo()] {
        let d = w.at(&to);
        d.preview().unwrap();
    }
    retitle(&w.desk(), "Release", "Publish");
    assert!(w.fake.sent().is_empty() && !w.path().join("TODO.md").exists());
}

#[test]
fn nothing_goes_out_when_the_destination_does_not_say_what_it_has() {
    let w = world();
    let d = w.at(&cm());
    w.fake.state().blind = true;
    assert!(matches!(press(&d), Err(Refusal::Unavailable(Unavailable::Failed(_)))));
    assert!(w.fake.sent().is_empty());
    assert_eq!(states(&d), ["new", "new", "new"]);
}

/// The real way to a program: arguments, stdin, and a program that never ends.
#[cfg(unix)]
#[test]
fn a_program_gets_its_arguments_and_stdin_as_they_are_and_is_cut_off_in_time() {
    use folio::host::tasks::programs::{Broken, Commands, Installed, Program};
    use std::time::Duration;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("cm");
    // `sh` writes the file: another test's fork cannot hold it open for writing.
    let body = "#!/bin/sh\nif [ \"$1\" = hang ]; then exec tail -f /dev/null; fi\nprintf '%s|' \"$@\"; cat; echo oops >&2; exit 3\n";
    let made = std::process::Command::new("/bin/sh")
        .args(["-c", "printf %s \"$1\" > \"$2\" && chmod 755 \"$2\"", "sh", body])
        .arg(&script)
        .status()
        .unwrap();
    assert!(made.success());
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let all = Installed::at(Some(script.clone()), None, Duration::from_secs(30));
    let out = all
        .run(Program::Cm, &args(&["--title=$(id) `x` 'y'", "--"]), "one\ntwo")
        .unwrap();
    assert_eq!((out.code, out.out.as_str()), (3, "--title=$(id) `x` 'y'|--|one\ntwo"));
    assert_eq!(out.why(), "oops");
    assert_eq!(all.run(Program::Gh, &[], "").unwrap_err(), Broken::Missing);
    let short = Installed::at(Some(script), None, Duration::from_millis(50));
    assert!(matches!(
        short.run(Program::Cm, &args(&["hang"]), ""),
        Err(Broken::Cut(_))
    ));
}

#[test]
fn a_change_during_the_creation_is_refused() {
    let w = world();
    let d = w.at(&cm());
    let refused = Arc::new(AtomicBool::new(true));
    let (other, all) = (w.desk(), refused.clone());
    w.fake.state().hook = Some(Arc::new(move || {
        let to = Destination::Markdown { file: "TODO.md".into() };
        let sending = other.choose(&to) == Err(folio_core::tasks::EditError::Sending);
        all.fetch_and(sending, Ordering::SeqCst);
    }));
    press(&d).unwrap();
    assert!(refused.load(Ordering::SeqCst));
    assert_eq!(w.fake.sent().len(), 3);
}
