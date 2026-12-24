//! The person's edits: laid over the document, refused on what they did not see.

use folio_core::tasks::Problem;
use folio_core::tasks::edit::address;
use proptest::prelude::*;
use rstest::rstest;

use super::*;

#[test]
fn edited_words_stay_and_the_rest_follows_the_document() {
    let d = doc(PLAN);
    let p = plan(&d, &Edits::default());
    let t = titled(&p, "Make a table");
    let edit = Edit::Words {
        task: t.id.clone(),
        base: t.version,
        title: " Make\n two  tables ".into(),
        description: t.description.clone(),
    };
    let e = with(&d, &Edits::default(), edit.clone()).unwrap();
    assert_eq!(
        with(&d, &e, edit),
        Err(EditError::Stale(t.id.clone())),
        "the same view twice"
    );
    let now = plan(&d, &e);
    assert_eq!(titled(&now, "Make two tables").description, "Make a table.");
    assert_eq!(before(&now, "Release"), ["Make two tables", "Read it first"]);
    let back: Edits = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(back, e);
}

#[test]
fn decisions_and_dependencies_can_be_changed_to_what_is_there() {
    let d = doc(PLAN);
    let p = plan(&d, &Edits::default());
    let (page, release) = (titled(&p, "Write a page"), id(&p, "Release"));
    let decide = |of: &[&str]| Edit::Decisions {
        task: page.id.clone(),
        base: page.version,
        decisions: of.iter().map(|s| s.to_string()).collect(),
    };
    let e = with(&d, &Edits::default(), decide(&["store"])).unwrap();
    assert_eq!(titled(&plan(&d, &e), "Write a page").decisions, ["store"]);
    let goal = with(&d, &e, decide(&["goal"]));
    assert!(matches!(goal, Err(EditError::Stale(_))));
    let none = with(&d, &Edits::default(), decide(&["goal"]));
    assert_eq!(none, Err(EditError::Unknown("goal".into())), "it is no decision");
    let after = Edit::After {
        task: page.id.clone(),
        base: page.version,
        after: vec![release, page.id.clone()],
    };
    let e = with(&d, &Edits::default(), after).unwrap();
    assert_eq!(
        before(&plan(&d, &e), "Write a page"),
        ["Release"],
        "no task follows itself"
    );
}

#[test]
fn a_merge_joins_sources_and_edges_and_leaves_no_link_to_itself() {
    let d = doc(
        "## A {#steps-a}\n\n- a\n\n## B {#steps-b depends_on=steps-a}\n\n- b\n\n\
                 ## C {#steps-c depends_on=steps-b,x}\n\n- c\n\n## D {#steps-d depends_on=steps-c}\n\n- d\n",
    );
    let p = plan(&d, &Edits::default());
    let (a, b, c) = (id(&p, "a"), id(&p, "b"), id(&p, "c"));
    let e = with(
        &d,
        &Edits::default(),
        Edit::Merge {
            into: b.clone(),
            from: c.clone(),
        },
    )
    .unwrap();
    let now = plan(&d, &e);
    assert_eq!(titles(&now), ["a", "b", "d"]);
    let t = titled(&now, "b");
    assert_eq!(t.description, "b\n\nc");
    assert_eq!((&t.depends_on, &t.missing), (&vec![a.clone()], &vec!["x".to_string()]));
    assert_eq!(
        t.sources.iter().map(|s| s.block.as_str()).collect::<Vec<_>>(),
        ["steps-b", "steps-c"]
    );
    assert_eq!(t.merged, std::slice::from_ref(&c));
    assert_eq!(before(&now, "d"), ["b"], "the edge to c leads to b now");
    // Again, into the first one: both go along.
    let e = with(
        &d,
        &e,
        Edit::Merge {
            into: a,
            from: b.clone(),
        },
    )
    .unwrap();
    let now = plan(&d, &e);
    let t = titled(&now, "a");
    assert!(t.depends_on.is_empty() && t.merged.contains(&b) && t.merged.contains(&c));
    assert_eq!(before(&now, "d"), ["a"]);
}

#[test]
fn a_removal_names_the_links_it_takes_and_can_be_undone() {
    let d = doc(PLAN);
    let p = plan(&d, &Edits::default());
    let (table, release) = (id(&p, "Make a table"), id(&p, "Release"));
    assert_eq!(p.followers(&table), std::slice::from_ref(&release));
    let blind = Edit::Remove {
        task: table.clone(),
        links: vec![],
    };
    assert_eq!(with(&d, &Edits::default(), blind), Err(EditError::Links(table.clone())));
    let e = with(
        &d,
        &Edits::default(),
        Edit::Remove {
            task: table.clone(),
            links: vec![release],
        },
    )
    .unwrap();
    let now = plan(&d, &e);
    assert_eq!(before(&now, "Release"), ["Read it first"]);
    assert_eq!(now.removed.iter().map(|t| &t.id).collect::<Vec<_>>(), [&table]);
    assert!(
        preview(&d, &record(e.clone(), file(), Relations::Text))
            .problems
            .is_empty()
    );
    let e = with(&d, &e, Edit::Restore { task: table }).unwrap();
    assert_eq!(plan(&d, &e), p);
}

#[test]
fn a_sent_task_is_neither_merged_nor_removed() {
    let d = doc(PLAN);
    let p = plan(&d, &Edits::default());
    let (a, b) = (id(&p, "Write a page"), id(&p, "Release"));
    let sent = |t: &Task| t.id == a;
    for edit in [
        Edit::Remove {
            task: a.clone(),
            links: vec![],
        },
        Edit::Merge {
            into: b.clone(),
            from: a.clone(),
        },
        Edit::Merge {
            into: a.clone(),
            from: b.clone(),
        },
    ] {
        assert_eq!(Edits::default().with(&d, &edit, sent), Err(EditError::Sent(a.clone())));
    }
}

#[test]
fn an_instruction_becomes_a_task_only_when_the_person_takes_it() {
    let d = doc(
        "## Goal {#goal}\n\nGo.\n\nq> {#t0001.1 kind=instruction state.1=completed report.1=\"Did.\"}\n\
                 q> Tell the users.\n\n## S {#steps}\n\n- a\n",
    );
    let p = plan(&d, &Edits::default());
    assert_eq!(titles(&p), ["a"]);
    let take = Edit::Take {
        message: p.unmatched[0].message.clone(),
    };
    let e = with(&d, &Edits::default(), take.clone()).unwrap();
    let now = plan(&d, &e);
    assert_eq!(titles(&now), ["a", "Tell the users"]);
    assert!(now.unmatched.is_empty());
    assert_eq!(now.tasks[1].sources[0].message, Some(p.unmatched[0].message.clone()));
    assert!(matches!(with(&d, &e, take), Err(EditError::Unknown(_))), "once");
}

#[test]
fn a_circle_and_an_edge_to_nowhere_hold_the_creation_until_they_are_corrected() {
    let d = doc(
        "## A {#steps-a depends_on=steps-b}\n\n- a\n\n## B {#steps-b depends_on=steps-a,gone}\n\n- b\n\n## C {#steps-c}\n\n- c\n",
    );
    let r = |e: &Edits| preview(&d, &record(e.clone(), file(), Relations::Text));
    let p = r(&Edits::default());
    let at = |t: &str| p.tasks.iter().find(|v| v.task.title == t).unwrap().task.clone();
    let (a, b) = (at("a"), at("b"));
    assert_eq!(
        p.problems,
        [
            Problem::Cycle {
                tasks: vec![a.id.clone(), b.id.clone()]
            },
            Problem::Dangling {
                task: b.id.clone(),
                missing: "gone".into()
            },
        ]
    );
    assert!(!p.ready());
    let free = Edit::After {
        task: b.id.clone(),
        base: b.version,
        after: vec![],
    };
    let e = with(&d, &Edits::default(), free).unwrap();
    let p = r(&e);
    assert!(p.problems.is_empty() && p.ready());
    let order: Vec<_> = p.tasks.iter().map(|v| v.task.title.as_str()).collect();
    assert_eq!(
        order,
        ["b", "a", "c"],
        "b goes first now, and c keeps its place after them"
    );
    let e = with(
        &d,
        &e,
        Edit::Select {
            task: b.id.clone(),
            selected: false,
        },
    )
    .unwrap();
    assert_eq!(
        r(&e).problems,
        [Problem::Unselected {
            task: a.id,
            after: b.id
        }]
    );
}

#[rstest]
#[case("https://docs.example/plan#steps", true)]
#[case(" http://docs.example:8080/a?b=c ", true)]
#[case("file:///home/someone/plan.md", false)]
#[case("/home/someone/plan.md", false)]
#[case("https://ann:secret@docs.example/", false)]
#[case("http://localhost:3000/plan", false)]
#[case("https://a b", false)]
#[case("javascript:alert(1)", false)]
fn only_an_address_others_can_open_is_a_link(#[case] url: &str, #[case] ok: bool) {
    assert_eq!(address(url).is_ok(), ok, "{url}");
}

proptest! {
    /// Whatever is merged and removed: no task follows itself or a task that is not there, and
    /// each stands after those before it.
    #[test]
    fn edits_keep_the_graph_whole(steps in proptest::collection::vec((0usize..5, 0usize..5, any::<bool>()), 0..8)) {
        let d = doc("## A {#steps-a}\n\n- a\n- b\n\n## B {#steps-b depends_on=steps-a}\n\n- c\n\n\
                     ## C {#steps-c depends_on=steps-b}\n\n- d\n- e\n");
        let all: Vec<TaskId> = plan(&d, &Edits::default()).tasks.iter().map(|t| t.id.clone()).collect();
        let mut e = Edits::default();
        for (x, y, merge) in steps {
            let task = all[x].clone();
            let edit = match merge {
                true => Edit::Merge { into: task, from: all[y].clone() },
                false => Edit::Remove { links: plan(&d, &e).followers(&task), task },
            };
            if let Ok(next) = with(&d, &e, edit) {
                e = next;
            }
            let p = preview(&d, &record(e.clone(), file(), Relations::Text));
            let circle = p.problems.iter().any(|p| matches!(p, Problem::Cycle { .. }));
            for (n, v) in p.tasks.iter().enumerate() {
                prop_assert!(v.task.missing.is_empty());
                for dep in &v.task.depends_on {
                    let at = p.tasks.iter().position(|o| &o.task.id == dep);
                    prop_assert!(at.is_some() && at != Some(n));
                    prop_assert!(circle || at < Some(n));
                }
            }
        }
    }
}
