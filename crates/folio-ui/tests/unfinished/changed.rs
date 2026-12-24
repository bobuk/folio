//! The place changes or goes while its field is open: what it said stays in sight, and nothing
//! is saved over the new words before the person confirmed it.

use super::*;

/// The document as `f` leaves it, under the open window.
fn change(host: &MemoryHost, w: &mut Win, f: impl FnOnce(&mut Document)) {
    let mut d = host.document();
    f(&mut d);
    host.set_document(d);
    w.settle();
}

fn cups(d: &mut Document) -> &mut Decision {
    match &mut d.blocks[2].content {
        Content::Decision(d) => d,
        Content::Text { .. } => panic!("not a decision"),
    }
}

fn new_words(d: &mut Document) {
    d.blocks[0].content = Content::Text {
        text: "The red pot.".into(),
    };
}

fn new_options(d: &mut Document) {
    cups(d).options[1] = DecisionOption {
        id: None,
        label: "c".into(),
        text: "Paper".into(),
    };
}

#[rstest]
#[case::question(Input::Own, |d: &mut Document| cups(d).question = "Which pots?".into(), "Which cups?\n\na) Glass\nb) Clay")]
#[case::options(Input::Own, new_options, "Which cups?\n\na) Glass\nb) Clay")]
#[case::text(Input::Edit, new_words, ONE)]
fn a_change_under_an_open_field_shows_what_was_there_before_any_save(
    #[case] input: Input,
    #[case] f: fn(&mut Document),
    #[case] was: &str,
    #[values(false, true)] parts: bool,
) {
    let host = if parts { host().with_decision_parts() } else { host() };
    let mut w = window(&host);
    input.open(&mut w);
    input.fill(&mut w, "my words");
    assert!(!w.has(input.was()), "nothing changed yet");
    change(&host, &mut w, f);
    assert!(w.words(input.was()).contains(was), "{}", w.words(input.was()));
    assert_eq!(input.text(&w).as_deref(), Some("my words"));
    // Seeing the change is no confirmation: the first save is still refused.
    w.cmd(Key::Enter);
    assert_eq!(host.applied(), [], "the first save wrote over new words");
    assert!(w.words(input.was()).contains(was), "a refusal took it away");
    // Another change asks once more, and what the person started from stays.
    change(&host, &mut w, |d| {
        d.blocks.iter_mut().for_each(|b| b.heading = Some("New".into()))
    });
    w.cmd(Key::Enter);
    assert_eq!(host.applied(), [], "a save wrote over words nobody confirmed");
    assert!(w.words(input.was()).contains(was));
    w.cmd(Key::Enter);
    assert_eq!(host.applied().len(), 1);
    assert_eq!(kept(&host), []);
}

#[test]
fn an_own_answer_shows_the_one_it_was_written_over() {
    let mut d = doc();
    cups(&mut d).own = Some("Tin".into());
    let host = MemoryHost::new(d, Policy::standalone()).with_unfinished();
    let mut w = window(&host);
    Input::Own.open(&mut w);
    Input::Own.fill(&mut w, "Steel");
    change(&host, &mut w, |d| cups(d).own = Some("Wood".into()));
    let (was, now) = (w.words("own-was"), w.words("own-now"));
    assert!(was.contains("Tin") && !was.contains("Wood"), "{was}");
    assert!(now.contains("Wood") && !now.contains("Tin"), "{now}");
    // With the decision gone the answer before is still there to read.
    change(&host, &mut w, |d| d.blocks.truncate(2));
    assert!(w.words("lost-was-0").contains("Tin"));
}

#[rstest]
#[case::ask(Input::Ask, ONE)]
#[case::reply(Input::Reply, "Which leaves?")]
#[case::own(Input::Own, "b) Clay")]
#[case::edit(Input::Edit, ONE)]
fn a_place_that_goes_under_an_open_field_leaves_the_words_and_what_it_said(#[case] input: Input, #[case] was: &str) {
    let host = host();
    let mut w = window(&host);
    input.open(&mut w);
    input.fill(&mut w, "my words");
    change(&host, &mut w, |d| {
        d.blocks = vec![text_block("other", ONE)];
        d.threads.clear();
    });
    // A question floats where the words were selected, so its field stays; the rest stood in
    // the place itself.
    assert_eq!(w.has(input.field()), input == Input::Ask);
    assert_eq!(w.words("lost-text-0"), "my words");
    assert!(w.words("lost-was-0").contains(was), "{}", w.words("lost-was-0"));
    w.cmd(Key::Enter);
    assert_eq!(host.applied(), [], "it went to other words");
    assert_eq!(at(&host, &input.place()).unwrap().text, "my words");
}

/// The quote of an open question is gone, or stands in several places.
#[rstest]
#[case::gone("The red pot.")]
#[case::twice("a blue kettle, a blue kettle,")]
fn an_open_question_keeps_what_the_block_said_when_its_quote_moves_on(#[case] now: &str) {
    let host = host();
    let mut w = window(&host);
    Input::Ask.open(&mut w);
    w.type_text("Why blue?");
    change(&host, &mut w, |d| d.blocks[0] = text_block("one", now));
    assert!(w.words("ask-was").contains(ONE));
    w.press("ask-send");
    assert_eq!(host.applied(), [], "the question went to other words");
    assert_eq!(Input::Ask.text(&w).as_deref(), Some("Why blue?"));
    assert_eq!(kept(&host)[0].place, Input::Ask.place());
}
