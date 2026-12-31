//! What the pointer does over a part: one click chooses, a drag or a double click selects, a
//! link opens, the own answer is edited by its button.

use folio_core::{CharRange, Kind, PartRange};
use folio_ui::{Host, MemoryHost, Writes};
use rstest::rstest;
use rune::Key;

use super::*;

/// The part's words `quote`, the `n`th time they are in its source.
fn words(d: &Decision, kind: PartKind, option: Option<usize>, quote: &str, n: usize) -> PartRange {
    let whole = CharRange { start: 0, end: 1 };
    let mut r = match option {
        Some(i) => PartRange::of_option(d, kind, i, whole),
        None => PartRange::new(d, kind, whole),
    }
    .unwrap();
    let byte = r.seen.match_indices(quote).nth(n).unwrap().0;
    let start = r.seen[..byte].chars().count();
    r.range = CharRange {
        start,
        end: start + quote.chars().count(),
    };
    r
}

/// Nothing was chosen and no field but the question's opened.
fn nothing_chosen(w: &Win, before: &Document) {
    assert_eq!(&w.host.document(), before);
    assert!(w.host.applied().is_empty(), "{:?}", w.host.applied());
    assert!(w.rt.state.editor.is_none(), "an editor opened");
}

#[test]
fn one_click_on_the_words_of_an_option_chooses_it_exactly_once() {
    for (kind, words) in [(PartKind::OptionLabel, "The label"), (PartKind::OptionText, "second")] {
        let mut w = opened(store(false));
        let base = block(&w).content_version();
        w.click_at(w.middle(&key(kind, Some(1)), words, 0));
        let pick = Op::person(Kind::Pick {
            block: "store".into(),
            option: 1,
            base: Some(base),
        });
        assert_eq!(w.host.applied(), [pick], "{kind}");
        assert_eq!(now(&w).chosen, Some(1));
        assert!(w.has("chosen-store-1") && !w.has("chosen-store-0"));
        assert!(w.rt.state.composer.is_none() && w.rt.state.editor.is_none());
    }
}

#[test]
fn a_click_beside_the_words_and_two_of_them_choose_once() {
    for clicks in [1, 2] {
        let mut w = opened(store(false));
        let [x, y, _, h] = w.rect("opt-store-1");
        let at = (x + 3.0, y + h - 3.0);
        match clicks {
            1 => w.click_at(at),
            _ => w.double_click_at(at),
        }
        assert_eq!(w.host.applied().len(), 1, "{clicks} clicks");
        assert_eq!(now(&w).chosen, Some(1));
    }
}

#[test]
fn the_choice_of_a_click_is_made_after_the_time_of_a_double_click_and_shows_before() {
    let mut w = opened(store(false));
    let at = w.middle(&key(PartKind::OptionText, Some(1)), "first", 0);
    w.rt.pointer_down(at.0, at.1);
    w.rt.pointer_up(at.0, at.1);
    w.rt.frame(0.1);
    assert!(w.host.applied().is_empty(), "chosen before a second click could come");
    w.rt.frame(0.03);
    // The box is on its way from the old row before the choice is made.
    let (old, new) = (w.rect("opt-store-0"), w.rect("opt-store-1"));
    let on_way = w.rect("box-store")[1];
    assert!(on_way > old[1] + 1.0 && on_way < new[1], "{on_way}: {old:?} to {new:?}");
    w.settle();
    assert_eq!(w.host.applied().len(), 1);
    let fill = |key: &str| {
        let els = w.rt.elements();
        els.iter().find(|e| e.key.as_deref() == Some(key)).unwrap().fill.a
    };
    assert!(!w.has("box-store"), "it is over");
    assert!(fill("opt-store-1") > 0.0 && fill("opt-store-0") == 0.0);
}

#[test]
fn a_click_on_an_option_changed_before_its_choice_is_refused() {
    let mut w = opened(store(false));
    let at = w.middle(&key(PartKind::OptionText, Some(1)), "first", 0);
    w.rt.pointer_down(at.0, at.1);
    w.rt.pointer_up(at.0, at.1);
    w.rt.frame(0.1);
    w.host
        .apply(revise(&w.host.document(), |d| d.options.swap(0, 1)))
        .unwrap();
    w.settle();
    w.settle();
    assert_eq!(w.host.applied().len(), 1, "only the agent's change");
    assert_eq!(now(&w).chosen, Some(0));
    assert!(w.has("pick-error-store"));
}

#[rstest]
#[case::bold("bold", 0, 0)]
#[case::code("code", 0, 0)]
#[case::first_list_item("notes", 0, 0)]
#[case::second_list_item("notes", 1, 1)]
#[case::table_cell("notes", 2, 2)]
fn a_drag_over_words_asks_about_them_and_chooses_nothing(
    #[case] quote: &str,
    #[case] text: usize,
    #[case] in_source: usize,
) {
    for (kind, option, name) in PARTS {
        let mut w = opened(store(true));
        let before = w.host.document();
        w.pick_words(&key(kind, option), quote, text);
        nothing_chosen(&w, &before);
        assert_eq!(w.quote().as_deref(), Some(quote), "{name}");
        w.write("why?");
        w.cmd(Key::Enter);
        let ask = Op::person(Kind::AskPart {
            thread: None,
            block: "store".into(),
            words: words(
                before.block("store").unwrap().content.decision().unwrap(),
                kind,
                option,
                quote,
                in_source,
            ),
            text: "why?".into(),
            kind: Default::default(),
        });
        assert_eq!(w.host.applied(), [ask], "{name}");
        assert_eq!(now(&w).own, Some(rich("own")), "{name}");
    }
}

#[test]
fn a_double_click_selects_a_word_and_chooses_nothing() {
    for (kind, option, name) in PARTS {
        let mut w = opened(store(true));
        let before = w.host.document();
        w.double_click_at(w.middle(&key(kind, option), "second", 0));
        w.settle();
        nothing_chosen(&w, &before);
        w.comment();
        assert_eq!(w.quote().as_deref(), Some("second"), "{name}");
        assert_eq!(w.rt.state.composer.as_ref().unwrap().words.as_ref().unwrap().part, kind);
    }
}

#[test]
fn a_click_on_the_question_the_own_answer_or_the_reason_does_nothing() {
    for (kind, option, _) in PARTS.into_iter().filter(|p| p.1.is_none()) {
        let mut w = opened(store(true));
        let before = w.host.document();
        w.click_at(w.middle(&key(kind, option), "second", 0));
        nothing_chosen(&w, &before);
        assert!(w.rt.state.composer.is_none());
    }
}

#[test]
fn a_link_opens_and_chooses_nothing() {
    for (kind, option, name) in PARTS {
        let mut w = opened(store(true));
        let before = w.host.document();
        w.click_at(w.middle(&key(kind, option), "guide", 0));
        assert_eq!(w.rt.take_url_requests(), [format!("https://example.com/{name}")]);
        nothing_chosen(&w, &before);
        assert!(w.rt.state.composer.is_none());
    }
}

#[test]
fn the_own_answer_is_edited_by_its_button() {
    let mut w = opened(store(true));
    w.press("own-edit-store");
    let e = w.rt.state.editor.as_ref().expect("no editor");
    assert_eq!((e.block.as_str(), e.writes), ("store", Writes::Own));
    assert_eq!(e.edit.text, rich("own"));
    assert!(w.host.applied().is_empty());
}

#[test]
fn with_no_own_answer_its_row_opens_the_field() {
    let mut w = opened(store(false));
    assert!(!w.has("own-edit-store"));
    w.press("own-store");
    assert!(w.rt.state.editor.is_some());
}

/// Between parts and options, both ways of the drag: the comment holds to the first part and has
/// all the words.
#[rstest]
#[case::label_to_text((PartKind::OptionLabel, Some(1)), (PartKind::OptionText, Some(1)), PartKind::OptionLabel)]
#[case::text_to_label((PartKind::OptionText, Some(1)), (PartKind::OptionLabel, Some(1)), PartKind::OptionLabel)]
#[case::between_options((PartKind::OptionText, Some(0)), (PartKind::OptionText, Some(1)), PartKind::OptionText)]
#[case::question_to_reason((PartKind::Question, None), (PartKind::Reason, None), PartKind::Question)]
fn a_selection_over_two_parts_is_one_comment_with_all_its_words(
    #[case] from: (PartKind, Option<usize>),
    #[case] to: (PartKind, Option<usize>),
    #[case] first_part: PartKind,
) {
    let mut w = opened(store(true));
    let before = w.host.document();
    let first = |o: Option<usize>| if o == Some(0) { "One" } else { "second" };
    let start = w.middle(&key(from.0, from.1), first(from.1), 0);
    let end = w.middle(&key(to.0, to.1), first(to.1), 0);
    w.drag(start, end);
    nothing_chosen(&w, &before);
    w.comment();
    w.write("why both?");
    w.cmd(Key::Enter);
    let doc = w.host.document();
    let t = doc.threads.last().unwrap();
    assert_eq!(t.anchor.part.as_ref().map(|p| p.kind), Some(first_part));
    let selected = t.messages[0].selected.as_ref().unwrap();
    assert_eq!(selected.blocks, ["store"]);
    assert!(selected.text.contains(&t.anchor.quote) && selected.text.len() > t.anchor.quote.len());
}

#[test]
fn a_drag_from_a_part_into_another_block_is_a_comment_on_both() {
    let mut doc = store(false);
    let text = Op::agent(Kind::Add {
        after: Some("store".into()),
        block: NewBlock {
            id: "after".into(),
            content: Content::Text {
                text: "Plain words".into(),
            },
            depends_on: vec![],
            section: None,
            heading: None,
            attrs: Default::default(),
        },
    });
    doc = apply(&doc, text, &Policy::standalone()).unwrap().document;
    let mut w = open(
        MemoryHost::new(doc, Policy::standalone()).with_decision_parts(),
        None,
        SIZE,
    );
    let from = w.middle(&key(PartKind::Reason, None), "second", 0);
    let to = w.middle("md-after", "words", 0);
    w.drag(from, to);
    let copied = w.copied().expect("nothing is copied");
    assert!(
        copied.starts_with("ond notes") && copied.ends_with("Plain words"),
        "{copied}"
    );
    w.comment();
    w.write("one story?");
    w.cmd(Key::Enter);
    let doc = w.host.document();
    let t = &doc.threads[0];
    assert_eq!(t.anchor.part.as_ref().map(|p| p.kind), Some(PartKind::Reason));
    let selected = t.messages[0].selected.as_ref().unwrap();
    assert_eq!(selected.blocks, ["store", "after"]);
    assert!(selected.text.ends_with("\n\nPlain words"), "{}", selected.text);
}

#[test]
fn words_picked_elsewhere_right_after_a_click_leave_its_choice() {
    let mut w = opened(store(false));
    let at = w.middle(&key(PartKind::OptionText, Some(1)), "first", 0);
    let (from, to) = w.ends(&key(PartKind::Reason, None), "second", 0);
    w.settle();
    w.rt.pointer_down(at.0, at.1);
    w.rt.pointer_up(at.0, at.1);
    w.rt.frame(0.05);
    w.rt.pointer_down(from.0, from.1);
    w.rt.pointer_move(to.0, to.1);
    w.rt.frame(0.05);
    w.rt.pointer_up(to.0, to.1);
    w.settle();
    assert_eq!(now(&w).chosen, Some(1));
    assert_eq!(w.host.applied().len(), 1);
    w.comment();
    assert_eq!(w.quote().as_deref(), Some("second"));
}
