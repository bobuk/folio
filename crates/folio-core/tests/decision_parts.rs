//! Questions on the parts of a decision (SPEC §2): the op checks the words against the
//! document as it is now, and an anchor resolves in its own part and nowhere else.

mod common;
#[path = "decision_parts/file.rs"]
mod file;
#[path = "decision_parts/loose.rs"]
mod loose;
#[path = "decision_parts/multiline.rs"]
mod multiline;

use common::{ask, ok, pick, t, version};
use folio_core::*;
use rstest::rstest;

/// «файлы» is in every part, twice in the text of option б.
fn store() -> Document {
    let option = |label: &str, text: &str| DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    };
    let decision = Decision {
        question: "Где хранить: база или файлы?".into(),
        options: vec![
            option("база", "Один файл SQLite, не файлы."),
            option("файлы", "Обычные файлы. Эти файлы читает git."),
            option("в", "Нигде, файлы не нужны."),
        ],
        chosen: Some(0),
        own: None,
        recommended: Some(0),
        reason: "Мне ближе файлы.".into(),
        decided_by: Author::Agent,
        confirmed_at: None,
        waits: None,
        product: false,
    };
    let write = Op::agent(Kind::Write {
        tldr: Tldr::default(),
        blocks: vec![NewBlock {
            id: "store".into(),
            section: None,
            heading: None,
            attrs: Attrs::default(),
            depends_on: vec![],
            content: Content::Decision(decision),
        }],
    });
    apply(&Document::default(), write, &Policy::standalone())
        .unwrap()
        .document
}

fn decision(d: &Document) -> &Decision {
    d.block("store").unwrap().content.decision().unwrap()
}

fn change(d: &Document, f: impl FnOnce(&mut Decision)) -> Document {
    let mut content = decision(d).clone();
    f(&mut content);
    let op = Op::agent(Kind::Revise {
        block: "store".into(),
        base: version(d, "store"),
        content: Content::Decision(content),
        depends_on: None,
        heading: None,
    });
    ok(d, op, &Policy::standalone())
}

/// The words of `part` at the `n`-th place they are at.
fn words(d: &Document, part: PartKind, option: Option<usize>, quote: &str, n: usize) -> PartRange {
    let whole = CharRange { start: 0, end: 0 };
    let mut r = match option {
        Some(i) => PartRange::of_option(decision(d), part, i, whole),
        None => PartRange::new(decision(d), part, whole),
    }
    .unwrap();
    let at = r.seen.match_indices(quote).nth(n).unwrap().0;
    let start = r.seen[..at].chars().count();
    r.range = CharRange {
        start,
        end: start + quote.chars().count(),
    };
    r
}

fn ask_part(words: PartRange) -> Op {
    Op::person(Kind::AskPart {
        thread: None,
        block: "store".into(),
        words,
        text: "почему?".into(),
        kind: Default::default(),
    })
}

fn asked(d: &Document, words: PartRange) -> Document {
    ok(d, ask_part(words), &Policy::standalone())
}

/// Where the last thread is now, as the part's words.
fn place(d: &Document) -> Result<(usize, String), Resolution> {
    let b = d.block("store").unwrap();
    let a = &d.threads.last().unwrap().anchor;
    match b.resolve(a) {
        Resolution::Resolved { start, end } => {
            let text = b.anchored_text(a).unwrap();
            Ok((start, text.chars().skip(start).take(end - start).collect()))
        }
        other => Err(other),
    }
}

fn own(d: &Document, text: &str) -> Document {
    let op = Op::person(Kind::Own {
        block: "store".into(),
        text: text.into(),
        base: None,
    });
    ok(d, op, &Policy::standalone())
}

#[rstest]
#[case(PartKind::Question, None, 22)]
#[case(PartKind::OptionLabel, Some(1), 0)]
#[case(PartKind::OptionText, Some(0), 21)]
#[case(PartKind::OptionText, Some(2), 7)]
#[case(PartKind::Own, None, 2)]
#[case(PartKind::Reason, None, 10)]
fn a_question_keeps_its_part_and_counts_characters_in_it(
    #[case] part: PartKind,
    #[case] option: Option<usize>,
    #[case] start: usize,
) {
    let d = own(&store(), "И файлы тоже.");
    let d = asked(&d, words(&d, part, option, "файлы", 0));
    let a = &d.threads[0].anchor;
    assert_eq!((a.quote.as_str(), a.start, a.end), ("файлы", start, start + 5));
    let p = a.part.as_ref().unwrap();
    assert_eq!(p.kind, part);
    assert_eq!(p.option.is_some(), option.is_some());
    if let Some(i) = option {
        assert_eq!(decision(&d).options[i].id, p.option);
        assert_eq!(decision(&d).options.iter().filter(|o| o.id.is_some()).count(), 1);
    }
    assert_eq!(place(&d), Ok((start, "файлы".into())));
}

#[test]
fn an_option_id_is_given_once_and_changes_no_version() {
    let mut d = store();
    let (before, question) = (version(&d, "store"), decision(&d).question_version());
    for (part, i) in [
        (PartKind::OptionText, 1),
        (PartKind::OptionLabel, 1),
        (PartKind::OptionText, 2),
    ] {
        d = asked(&d, words(&d, part, Some(i), if i == 1 { "файлы" } else { "Нигде" }, 0));
    }
    let ids: Vec<Option<&str>> = decision(&d)
        .options
        .iter()
        .map(|o| o.id.as_ref().map(|i| i.as_str()))
        .collect();
    assert_eq!(ids, [None, Some("o0001"), Some("o0002")]);
    assert_eq!(
        (version(&d, "store"), decision(&d).question_version()),
        (before, question)
    );
}

/// The versions of documents written before options had ids, by the SHA-256 of their JSON.
#[test]
fn the_question_version_is_the_one_older_folios_wrote() {
    let mut d = common::decision_content(None);
    d.options[0].id = OptionId::from_number(7);
    assert_eq!(d.question_version().to_string(), "82766c66789d3d94570a2573cab1049a");
}

#[test]
fn a_new_order_keeps_the_option_and_new_words_keep_the_quote() {
    let d = store();
    let d = asked(&d, words(&d, PartKind::OptionText, Some(1), "файлы", 1));
    assert_eq!(place(&d), Ok((19, "файлы".into())));
    let d = change(&d, |x| x.options.reverse());
    let d = change(&d, |x| x.options.swap(0, 1));
    assert_eq!(decision(&d).options[0].label, "файлы");
    assert_eq!(place(&d), Ok((19, "файлы".into())));
    let d = change(&d, |x| {
        x.options[0].label = "git".into();
        x.options[0].text = "Да: обычные файлы. Эти файлы читает git.".into();
    });
    assert_eq!(place(&d), Ok((23, "файлы".into())));
}

#[test]
fn an_option_that_is_gone_orphans_its_threads_and_its_id_is_never_given_again() {
    let d = store();
    let d = asked(&d, words(&d, PartKind::OptionText, Some(2), "файлы", 0));
    let d = change(&d, |x| {
        x.options.pop();
    });
    assert_eq!(place(&d), Err(Resolution::Orphaned));
    // The same words in the other parts, and a new option with the same text, do not take it.
    let d = change(&d, |x| {
        x.options.push(DecisionOption {
            id: None,
            label: "в".into(),
            text: "Нигде, файлы не нужны.".into(),
        })
    });
    assert_eq!(place(&d), Err(Resolution::Orphaned));
    let d = asked(&d, words(&d, PartKind::OptionText, Some(2), "файлы", 0));
    assert_eq!(decision(&d).options[2].id.as_ref().unwrap().as_str(), "o0002");
    assert_eq!(
        d.block("store").unwrap().resolve(&d.threads[0].anchor),
        Resolution::Orphaned
    );
}

#[test]
fn words_gone_from_their_part_are_orphaned_though_other_parts_have_them() {
    let d = store();
    let d = asked(&d, words(&d, PartKind::Reason, None, "файлы", 0));
    let d = change(&d, |x| x.reason = "Так проще.".into());
    assert_eq!(place(&d), Err(Resolution::Orphaned));
}

#[test]
fn words_repeated_with_no_context_left_are_ambiguous() {
    let d = store();
    let d = asked(&d, words(&d, PartKind::OptionText, Some(1), "файлы", 1));
    let d = change(&d, |x| x.options[1].text = "Все файлы и новые файлы тут".into());
    assert_eq!(place(&d), Err(Resolution::Ambiguous { count: 2 }));
}

#[test]
fn another_choice_moves_no_thread_and_takes_the_own_answer_away() {
    let d = own(&store(), "Свои файлы.");
    let d = asked(&d, words(&d, PartKind::OptionText, Some(1), "файлы", 0));
    let chosen = ok(&d, pick("store", 2), &Policy::standalone());
    assert_eq!(place(&chosen), Ok((8, "файлы".into())));

    let d = asked(&d, words(&d, PartKind::Own, None, "файлы", 0));
    assert_eq!(place(&own(&d, "Всё же свои файлы.")), Ok((12, "файлы".into())));
    assert_eq!(place(&own(&d, "На бумаге.")), Err(Resolution::Orphaned));
    let chosen = ok(&d, pick("store", 1), &Policy::standalone());
    assert_eq!(
        place(&chosen),
        Err(Resolution::Orphaned),
        "the option's words do not take it"
    );
}

#[test]
fn an_agent_that_leaves_the_ids_out_keeps_them_where_the_option_is_the_same() {
    let d = store();
    let d = asked(&d, words(&d, PartKind::OptionText, Some(1), "файлы", 0));
    let forget = |x: &mut Decision| x.options.iter_mut().for_each(|o| o.id = None);
    let same = change(&d, |x| {
        forget(x);
        x.options.reverse();
    });
    assert_eq!(place(&same), Ok((8, "файлы".into())));
    let other = change(&d, |x| {
        forget(x);
        x.options[1].text = "Обычные файлы.".into();
    });
    assert_eq!(place(&other), Err(Resolution::Orphaned), "a label is no identity");
}

#[test]
fn two_options_with_one_id_are_refused() {
    let d = store();
    let mut content = decision(&d).clone();
    content.options[0].id = OptionId::from_number(1);
    content.options[1].id = OptionId::from_number(1);
    let op = Op::agent(Kind::Revise {
        block: "store".into(),
        base: version(&d, "store"),
        content: Content::Decision(content),
        depends_on: None,
        heading: None,
    });
    let refused = apply(&d, op, &Policy::standalone()).unwrap_err();
    assert_eq!(refused.rule(), "decision.option_ids");
}

/// The document changed after the words were picked and before the op came.
#[rstest]
#[case::the_option_moved(|x: &mut Decision| x.options.reverse(), Ok(19))]
#[case::words_before_it_changed(|x: &mut Decision| x.options[1].text = "Простые файлы. Эти файлы читает git.".into(), Err("part.option"))]
#[case::the_option_went(|x: &mut Decision| { x.options.remove(1); }, Err("part.option"))]
#[case::another_part_changed(|x: &mut Decision| x.reason = "Другая причина.".into(), Ok(19))]
fn words_picked_in_an_option_without_an_id_need_the_same_option(
    #[case] f: fn(&mut Decision),
    #[case] want: Result<usize, &str>,
) {
    let d = store();
    let op = ask_part(words(&d, PartKind::OptionText, Some(1), "файлы", 1));
    let now = change(&d, f);
    match (apply(&now, op, &Policy::standalone()), want) {
        (Ok(c), Ok(start)) => assert_eq!(place(&c.document), Ok((start, "файлы".into()))),
        (Err(e), Err(rule)) => assert_eq!(e.rule(), rule),
        (got, want) => panic!("{got:?}, not {want:?}"),
    }
}

#[rstest]
#[case::the_words_moved("Да, обычные файлы. Эти файлы читает git.", Ok(23))]
#[case::their_context_went("Одни файлы.", Err("part.moved"))]
#[case::only_a_look_alike_is_left("Обычные файлы. Их читает git.", Err("part.moved"))]
#[case::the_context_is_there_twice("Эти файлы читает git. Эти файлы читает git. Вот.", Err("part.moved"))]
#[case::the_words_went("Обычный каталог.", Err("part.moved"))]
fn old_coordinates_never_land_on_other_words(#[case] text: &str, #[case] want: Result<usize, &str>) {
    let d = store();
    let d = asked(&d, words(&d, PartKind::OptionLabel, Some(1), "файлы", 0));
    let op = ask_part(words(&d, PartKind::OptionText, Some(1), "файлы", 1));
    let now = change(&d, |x| x.options[1].text = text.into());
    match (apply(&now, op, &Policy::standalone()), want) {
        (Ok(c), Ok(start)) => assert_eq!(place(&c.document), Ok((start, "файлы".into()))),
        (Err(e), Err(rule)) => assert_eq!(e.rule(), rule),
        (got, want) => panic!("{got:?}, not {want:?}"),
    }
}

#[test]
fn an_own_answer_taken_away_refuses_the_question_on_it() {
    let d = own(&store(), "Свои файлы.");
    let op = ask_part(words(&d, PartKind::Own, None, "файлы", 0));
    let now = ok(&d, pick("store", 1), &Policy::standalone());
    assert_eq!(apply(&now, op, &Policy::standalone()).unwrap_err().rule(), "part.gone");
}

#[test]
fn a_thread_without_a_part_is_on_the_words_of_the_answer_as_before() {
    let d = store();
    let d = ok(&d, ask("store", 10, 16, "какой?"), &Policy::standalone());
    let a = &d.threads[0].anchor;
    assert_eq!((a.quote.as_str(), &a.part), ("SQLite", &None));
    assert!(!serde_json::to_string(a).unwrap().contains("part"));
    let d = ok(&d, pick("store", 1), &Policy::standalone());
    assert_eq!(place(&d), Err(Resolution::Orphaned));
}

#[test]
fn a_thread_moves_to_a_part_by_the_same_rules() {
    let d = store();
    let d = ok(&d, ask("store", 10, 16, "какой?"), &Policy::standalone());
    let op = Op::agent(Kind::ReanchorPart {
        thread: t(1),
        words: words(&d, PartKind::Question, None, "база", 0),
        block: None,
    });
    let d = ok(&d, op, &Policy::standalone());
    assert_eq!(place(&d), Ok((13, "база".into())));
}

#[test]
fn only_the_person_asks() {
    let d = store();
    let mut op = ask_part(words(&d, PartKind::Reason, None, "файлы", 0));
    op.by = Author::Agent;
    assert_eq!(apply(&d, op, &Policy::standalone()).unwrap_err().rule(), "rights");
}
