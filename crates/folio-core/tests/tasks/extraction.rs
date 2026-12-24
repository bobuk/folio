//! What becomes a task, what goes with it, and what never does.

use folio_core::result::Choice;
use folio_core::tasks::extract::{extract, is_step};
use folio_core::{InstructionState, Section};
use rstest::rstest;

use super::*;

#[test]
fn the_example_of_the_docs_gives_its_three_steps_with_their_decision() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/example.md")).unwrap();
    let src = src.replace("- [ ] a) **SQLite**", "- [x] a) **SQLite**");
    let p = extract(&parse(&src).doc);
    assert_eq!(
        titles(&p),
        [
            "Read notes from the local store first, then refresh",
            "Queue edits while offline and send them in order",
            "Show a small mark on notes that are not sent yet",
        ]
    );
    for (n, t) in p.tasks.iter().enumerate() {
        assert_eq!(t.decisions, ["store"]);
        assert!(t.depends_on.is_empty(), "items of one list do not follow each other");
        assert!(t.instructions.is_empty(), "a question is no work");
        assert_eq!((t.sources[0].block.as_str(), t.sources[0].item), ("steps", Some(n + 1)));
        assert!(t.selected);
    }
    assert_eq!(
        p.tasks[1].description,
        "Queue edits while offline and send them in order."
    );
    assert_eq!(
        p.loose_decisions().map(|d| d.block.as_str()).collect::<Vec<_>>(),
        ["conflicts"]
    );
}

#[test]
fn edges_come_only_from_depends_on_and_decisions_are_context() {
    let p = extract(&doc(PLAN));
    assert_eq!(titles(&p), ["Make a table", "Read it first", "Release", "Write a page"]);
    assert_eq!(before(&p, "Release"), ["Make a table", "Read it first"]);
    for t in ["Make a table", "Read it first", "Write a page"] {
        assert!(
            before(&p, t).is_empty(),
            "{t} stands beside another one and does not follow it"
        );
    }
    assert_eq!(titled(&p, "Make a table").decisions, ["store"]);
    assert!(
        titled(&p, "Release").decisions.is_empty(),
        "only what the block itself names"
    );
    assert_eq!(titled(&p, "Release").description, "Ship it on Monday.");
    assert_eq!(titled(&p, "Release").sources[0].item, None);
}

#[rstest]
#[case("## A {#steps}\n\nx\n", true)]
#[case("## A {#steps-server}\n\nx\n", true)]
#[case("## A {#step2}\n\nx\n", true)]
#[case("## A {#rollout .steps}\n\nx\n", true)]
#[case("## A {#w1 .what}\n\nx\n", true)]
#[case("## A {#stepstone}\n\nx\n", false)]
#[case("## Steps {#rollout}\n\n1. x\n", false)]
#[case("## A {#steps .check}\n\n1. x\n", false)]
#[case("## A {#steps .decision by=agent}\n\nQ?\n\n- [x] a) x\n- [ ] b) y\n", false)]
fn a_step_is_known_by_its_structure_and_not_by_its_words(#[case] body: &str, #[case] step: bool) {
    let d = doc(body);
    assert_eq!(is_step(&d.blocks[0]), step);
    assert_eq!(extract(&d).tasks.len(), step as usize);
}

#[test]
fn every_block_of_the_section_what_is_work_except_a_decision() {
    let d = doc("## P {#p1 .what}\n\nBefore:\n\n- a\n  - inside a\n- [x] b\n\n## Q {#p2 .what}\n\nOne thing.\n");
    assert_eq!(d.blocks[0].section, Some(Section::What));
    let p = extract(&d);
    assert_eq!(titles(&p), ["a", "b", "Q"]);
    assert_eq!(p.tasks[0].description, "a\n- inside a");
    assert_eq!(p.tasks[0].sources[0].around, "Before:");
    assert!(!p.tasks[1].selected, "a ticked item is done already");
}

#[test]
fn a_choice_of_an_option_and_an_own_answer_both_go_with_the_task() {
    let d = doc(
        "## A {#a .decision by=agent}\n\nWhich?\n\n- [x] a) One\n- [ ] b) Two\n- own:\n\n\
                 ## B {#b .decision by=agent}\n\nHow?\n\n- [ ] a) Fast\n- [ ] b) Slow\n- [x] own: By hand\n\n\
                 ## C {#c .decision}\n\nWhen?\n\n- [ ] a) Now {rec}\n- [ ] b) Later\n- own:\n\n\
                 ## S {#steps depends_on=a,b,c}\n\nDo it.\n",
    );
    let p = extract(&d);
    let got: Vec<_> = p
        .decisions
        .iter()
        .map(|d| (d.block.as_str(), &d.choice, d.answer.as_str()))
        .collect();
    let one = Choice::Option {
        index: 0,
        label: "a".into(),
    };
    assert_eq!(got, [("a", &one, "One"), ("b", &Choice::Own, "By hand")]);
    let all = format!(
        "{:?}",
        preview(&d, &record(Edits::default(), file(), Relations::Text)).outgoing
    );
    for never in ["Two", "Fast", "Slow", "Now", "When?"] {
        assert!(!all.contains(never), "an option nobody chose went out: {never}");
    }
}

/// Instructions in each state, on one item, on a whole block, and away from the steps; and
/// everything that is no instruction.
const TALK: &str = "## Goal {#goal}

Open with no network.

q> {#t0001.1 kind=instruction state.1=open}
q> Tell the users.

## Steps {#steps}

1. Make a table.
2. Read it first.

q> {#t0002.1 «Make a table» ctx=\"1. |Make a table|.\" at=3 kind=instruction state.1=open}
q> Name it notes.
q> {#t0002.2 kind=instruction state.1=completed report.1=\"Indexed.\"}
q> Index it.
q> {#t0002.3 kind=instruction state.1=not_performed report.1=\"No such column.\"}
q> Drop the old column.
q> {#t0002.4 kind=question state.1=withdrawn}
q> Taken back.

q> {#t0003.1 «Read it» ctx=\"2. |Read it| first.\" at=20 closed kind=instruction state.1=open}
q> Closed and still work.

q> {#t0004.1 kind=instruction state.1=open}
q> About all steps.

q> {#t0005.1 «Read it» ctx=\"2. |Read it| first.\" at=20 kind=question}
q> A plain question?

q> {#t0006.1 «Read it» ctx=\"2. |Read it| first.\" at=20}
q> Older than the kinds.
a> {#t0006.2 re=t0006.1}
a> Here.
s> {#s0001 base=00000000000000000000000000000000 status=proposed re=t0006.1}
s> A suggested step
q> {#t0006.3}
q> Inherited.
";

#[test]
fn instructions_go_with_the_task_they_stand_on_and_the_rest_is_shown_apart() {
    let p = extract(&doc(TALK));
    assert_eq!(titles(&p), ["Make a table", "Read it first"], "talk makes no tasks");
    let of = |t: &str| {
        let all = titled(&p, t).instructions.iter();
        all.map(|i| (i.text.clone(), i.state, i.remaining)).collect::<Vec<_>>()
    };
    use InstructionState::*;
    assert_eq!(
        of("Make a table"),
        [
            ("Name it notes.".into(), Open, true),
            ("Index it.".into(), Completed, false),
            ("Drop the old column.".into(), NotPerformed, false),
        ]
    );
    assert_eq!(of("Read it first"), [("Closed and still work.".into(), Open, true)]);
    let report = titled(&p, "Make a table").instructions[1].report.as_ref().unwrap();
    assert_eq!(report.text, "Indexed.");
    let apart: Vec<_> = p
        .unmatched
        .iter()
        .map(|i| (i.block.as_str(), i.text.as_str()))
        .collect();
    assert_eq!(apart, [("goal", "Tell the users."), ("steps", "About all steps.")]);
}

#[test]
fn nothing_but_open_instructions_and_steps_is_new_work() {
    let d = doc(TALK);
    let r = record(Edits::default(), file(), Relations::Text);
    let all: String = preview(&d, &r).outgoing.iter().map(|p| p.body.clone()).collect();
    assert!(all.contains("«Make a table»: Name it notes.") && all.contains("Closed and still work."));
    for never in [
        "Index it",
        "old column",
        "Taken back",
        "plain question",
        "Older than",
        "Inherited",
        "suggested",
    ] {
        assert!(!all.contains(never), "«{never}» went out as work");
    }
}

#[test]
fn an_identity_stays_when_other_items_come_and_move_and_twins_differ() {
    let p = extract(&doc("## S {#steps}\n\n- a\n- b\n- a\n"));
    let q = extract(&doc("## Other {#steps}\n\n- new\n- b\n- a\n- a\n"));
    assert_eq!(id(&p, "b"), id(&q, "b"));
    assert_ne!(p.tasks[0].id, p.tasks[2].id);
    let mine: Vec<_> = p.tasks.iter().filter(|t| t.title == "a").map(|t| &t.id).collect();
    let theirs: Vec<_> = q.tasks.iter().filter(|t| t.title == "a").map(|t| &t.id).collect();
    assert_eq!(mine, theirs);
    let whole = |words: &str| {
        extract(&doc(&format!("## S {{#steps}}\n\n{words}\n"))).tasks[0]
            .id
            .clone()
    };
    assert_eq!(
        whole("One text."),
        whole("Another text."),
        "a block with no list is its block"
    );
}
