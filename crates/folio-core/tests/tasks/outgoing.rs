//! The preview: the words that go out, the states at a destination, and what makes an approval
//! old.

use folio_core::tasks::send::{Made, Sent, SentState};
use folio_core::tasks::{TaskState, Visibility, document_key};

use super::*;

fn issues() -> Destination {
    Destination::GitHub {
        repository: "Acme/Notes".into(),
    }
}

fn sent(p: &Preview, title: &str, state: SentState) -> (TaskId, Sent) {
    let out = p.outgoing.iter().find(|o| o.title == title).unwrap();
    let words = folio_core::tasks::preview::words_of(out);
    let s = Sent {
        state,
        at: 5,
        title: title.into(),
        merged: vec![],
        words,
    };
    (out.task.clone(), s)
}

fn made(n: &str) -> SentState {
    SentState::Created(Made {
        id: n.into(),
        name: format!("#{n}"),
        link: Some(format!("https://git.example/{n}")),
        warning: None,
    })
}

#[test]
fn a_task_goes_out_whole_with_its_decision_its_place_and_its_mark() {
    let d = doc(PLAN);
    let mut r = record(Edits::default(), file(), Relations::Text);
    r.edits = with(
        &d,
        &r.edits,
        Edit::Link {
            url: Some("https://docs.example/plan".into()),
        },
    )
    .unwrap();
    let p = preview(&d, &r);
    let ids: Vec<_> = p.outgoing.iter().map(|o| o.task.to_string()).collect();
    let words: Vec<String> = p
        .outgoing
        .iter()
        .map(|o| format!("# {}\n{}", o.title, o.body))
        .collect();
    let mut words = words.join("\n\n=====\n\n");
    for (n, id) in ids.iter().enumerate() {
        words = words.replace(id.as_str(), &format!("ID{n}"));
    }
    insta::assert_snapshot!(words, @r"
    # Make a table
    Make a table.

    **Decisions**

    - Where do notes live?

      → a) SQLite

    Source: [Offline notes](<https://docs.example/plan>), `#steps`, item 1

    <!-- folio-task: 0123456789abcdef/ID0 -->

    =====

    # Read it first
    Read it first.

    **Decisions**

    - Where do notes live?

      → a) SQLite

    Source: [Offline notes](<https://docs.example/plan>), `#steps`, item 2

    <!-- folio-task: 0123456789abcdef/ID1 -->

    =====

    # Release
    Ship it on Monday.

    **After**

    - Make a table
    - Read it first

    Source: [Offline notes](<https://docs.example/plan>), `#release`

    <!-- folio-task: 0123456789abcdef/ID2 -->

    =====

    # Write a page
    Write a page.

    Source: [Offline notes](<https://docs.example/plan>), `#step-docs`, item 1

    <!-- folio-task: 0123456789abcdef/ID3 -->
    ");
}

#[test]
fn edges_are_words_only_where_the_destination_has_no_relationships() {
    let d = doc(PLAN);
    let body = |relations| {
        let p = preview(&d, &record(Edits::default(), issues(), relations));
        let o = p.outgoing.into_iter().find(|o| o.title == "Release").unwrap();
        assert_eq!(
            o.after.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
            ["Make a table", "Read it first"]
        );
        o.body
    };
    assert!(!body(Relations::Native).contains("After"));
    for r in [Relations::TextOldCommand, Relations::TextRepository, Relations::Text] {
        assert!(body(r).contains("**After**\n\n- Make a table\n- Read it first"));
    }
}

#[test]
fn no_path_of_this_computer_is_in_what_goes_out() {
    let d =
        doc("## S {#steps}\n\n- Edit /work/app/src/a.rs and /home/someone/x.txt\n- Read `C:\\Users\\someone\\b.md`\n");
    let r = record(Edits::default(), file(), Relations::Text);
    let p = Preview::of(&d, &r, &["/work/app".into()], false);
    let all = format!("{:?}", p.outgoing);
    for never in ["/work", "/home", "ann", "C:"] {
        assert!(!all.contains(never), "{never} is in {all}");
    }
    assert!(p.outgoing[0].body.contains("Edit src/a.rs and …/x.txt"));
    assert!(
        p.tasks[0].task.description.contains("/home/someone"),
        "the person sees their own words"
    );
}

#[test]
fn the_title_of_the_document_has_no_path_of_this_computer_and_is_part_of_the_approval() {
    let mut d = doc(PLAN);
    let mut r = record(Edits::default(), file(), Relations::Text);
    let mut titled = |title: &str, r: &Record| {
        d.meta.title = Some(title.into());
        Preview::of(&d, r, &["/work/app".into()], false)
    };
    let p = titled("Move /work/app/a.md to /home/someone/b.md", &r);
    assert_eq!(p.title.as_deref(), Some("Move a.md to …/b.md"));
    assert!(p.outgoing[0].body.contains("Source: Move a.md to …/b.md, `#steps`"));

    // A link drops the brackets of the title; the heading of a file keeps them.
    r.edits.link = Some("https://docs.example/plan".into());
    let (one, other) = (titled("Plan [a]", &r), titled("Plan a", &r));
    assert_eq!(one.outgoing, other.outgoing);
    assert_ne!(one.words, other.words);
}

#[test]
fn states_come_back_from_the_record_and_hold_what_follows() {
    let d = doc(PLAN);
    let mut r = record(Edits::default(), issues(), Relations::Native);
    let p = preview(&d, &r);
    let there = [
        sent(&p, "Make a table", made("7")),
        sent(
            &p,
            "Read it first",
            SentState::Failed {
                error: "refused".into(),
            },
        ),
        sent(&p, "Write a page", SentState::Sending { error: None }),
    ];
    r.sent.insert(issues().key(), there.into());
    let p = preview(&d, &r);
    let state = |t: &str| &p.tasks.iter().find(|v| v.task.title == t).unwrap().state;
    assert!(matches!(state("Make a table"), TaskState::Created { made, changed: false } if made.name == "#7"));
    assert_eq!(
        state("Read it first"),
        &TaskState::Failed {
            error: "refused".into()
        }
    );
    let by = p
        .tasks
        .iter()
        .find(|v| v.task.title == "Read it first")
        .unwrap()
        .task
        .id
        .clone();
    assert_eq!(state("Release"), &TaskState::Blocked { by: vec![by] });
    assert_eq!(
        state("Write a page"),
        &TaskState::Unresolved { error: None },
        "nobody sends it now"
    );
    assert_eq!(Preview::of(&d, &r, &[], true).tasks[3].state, TaskState::Sending);
    let next: Vec<_> = p.outgoing.iter().map(|o| o.title.as_str()).collect();
    assert_eq!(
        next,
        ["Read it first", "Release", "Write a page"],
        "what is there is not sent again"
    );

    let t = p.tasks[0].task.clone();
    let edit = Edit::Words {
        task: t.id,
        base: t.version,
        title: "Other".into(),
        description: t.description,
    };
    r.edits = with(&d, &r.edits, edit).unwrap();
    let p = preview(&d, &r);
    assert!(matches!(p.tasks[0].state, TaskState::Created { changed: true, .. }));
    assert!(
        !p.outgoing.iter().any(|o| o.title == "Other"),
        "an edit is not sent by itself"
    );

    r.destination = Some(file());
    assert!(
        preview(&d, &r).tasks.iter().all(|v| v.state == TaskState::New),
        "another place has none of them"
    );
}

#[test]
fn a_task_whose_words_left_the_document_is_still_shown_with_its_link() {
    let d = doc(PLAN);
    let mut r = record(Edits::default(), issues(), Relations::Native);
    let there = sent(&preview(&d, &r), "Write a page", made("9"));
    r.sent.insert(issues().key(), [there].into());
    let p = preview(&doc("## S {#steps}\n\n- Other work\n"), &r);
    assert_eq!(p.earlier.len(), 1);
    assert_eq!(p.earlier[0].title, "Write a page");
    assert!(matches!(&p.earlier[0].state, TaskState::Created { made, .. } if made.id == "9"));
}

#[test]
fn what_the_person_approves_changes_with_the_place_the_readers_the_choice_and_the_words() {
    let d = doc(PLAN);
    let r = record(Edits::default(), issues(), Relations::Native);
    let words = |r: &Record| preview(&d, r).words;
    let first = words(&r);
    assert_eq!(words(&r), first);
    let t = preview(&d, &r).tasks[0].task.clone();
    let mut others = vec![];
    for relations in [Relations::Native, Relations::Text] {
        let mut o = record(Edits::default(), file(), relations);
        others.push(o.clone());
        o.destination = Some(Destination::GitHub {
            repository: "acme/other".into(),
        });
        others.push(o);
    }
    let mut seen = r.clone();
    seen.report.as_mut().unwrap().visibility = Some(Visibility::Public);
    others.push(seen);
    for edit in [
        Edit::Select {
            task: t.id.clone(),
            selected: false,
        },
        Edit::Link {
            url: Some("https://docs.example/x".into()),
        },
        Edit::Words {
            task: t.id.clone(),
            base: t.version,
            title: t.title.clone(),
            description: "New.".into(),
        },
        Edit::After {
            task: t.id.clone(),
            base: t.version,
            after: vec![preview(&d, &r).tasks[3].task.id.clone()],
        },
    ] {
        others.push(Record {
            edits: with(&d, &r.edits, edit).unwrap(),
            ..r.clone()
        });
    }
    for o in others {
        assert_ne!(words(&o), first, "{:?} {:?}", o.destination, o.edits);
    }
}

#[test]
fn the_same_place_has_one_key_and_a_document_one_identity() {
    let key = |r: &str| Destination::GitHub { repository: r.into() }.key();
    assert_eq!(key("Acme/Notes"), key("github.com/acme/notes"));
    assert_ne!(key("acme/notes"), key("git.example/acme/notes"));
    let d = doc(PLAN);
    assert_eq!(document_key("plan.md", &d), document_key("plan.md", &d));
    assert_ne!(document_key("plan.md", &d), document_key("other.md", &d));
    assert_eq!(document_key("plan.md", &d).len(), 16);
}

#[test]
fn a_preview_reads_back_from_its_json() {
    let d = doc(PLAN);
    let mut r = record(Edits::default(), issues(), Relations::Native);
    let there = sent(&preview(&d, &r), "Make a table", made("7"));
    r.sent.insert(issues().key(), [there].into());
    let p = preview(&d, &r);
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<Preview>(&json).unwrap(), p);
    let back: Record = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
    assert_eq!(back, r);
}
