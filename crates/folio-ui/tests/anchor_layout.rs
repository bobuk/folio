//! Where the cards of threads stand (SPEC §7, «Threads beside their words»): the boxes of a real
//! headless layout, in a wide page and in a narrow one.

mod common;

use common::beside::*;
use common::*;
use folio_core::{Changes, Error, Kind, Op, PartKind, Policy, ThreadId};
use folio_ui::{Host, Look, MemoryHost, Notify, Parts, Snapshot, Window};
use rstest::rstest;
use rune::{El, el};

/// The card is at the height of `y`, a line's top.
fn at_line(w: &Win, t: &ThreadId, y: f32) {
    let top = w.card(t)[1];
    assert!((top - y).abs() < 6.0, "the card of {t} is at {top}, its words at {y}");
}

/// No card is over the next one, and they go down in this order.
fn stacked(w: &Win, all: &[&ThreadId]) {
    for pair in all.windows(2) {
        let ([_, a, _, h], [_, b, _, _]) = (w.card(pair[0]), w.card(pair[1]));
        assert!(a + h <= b, "{} ends at {}, {} starts at {b}", pair[0], a + h, pair[1]);
    }
}

#[test]
fn in_a_wide_page_a_card_is_at_the_first_line_of_its_quote() {
    let long = "One more line of the plan.\n\n".repeat(12);
    let text = format!("The daemon reads every note.\n\n{long}The index lives in memory only.");
    let h = host(texts(&[("plan", &text)]));
    let (far, near) = (ask(&h, "plan", Some("in memory")), ask(&h, "plan", Some("every note")));
    let w = opened(&h, LANE);
    at_line(&w, &near, w.line("The daemon")[1]);
    at_line(&w, &far, w.line("The index lives")[1]);
    let words = w.rect("md-plan");
    for t in [&near, &far] {
        let [x, _, width, _] = w.card(t);
        assert!(x >= words[0] + words[2], "over the text");
        assert!(x + width <= LANE.0, "out of the window");
    }
}

#[test]
fn a_quote_over_several_lines_has_its_card_at_the_first_one() {
    let text = format!(
        "Start here. {}",
        "Many words fill many lines of this paragraph. ".repeat(12)
    );
    let h = host(texts(&[("plan", &text)]));
    let t = ask(&h, "plan", Some(text.trim_start_matches("Start here. ").trim_end()));
    let w = opened(&h, LANE);
    assert!(w.rect("md-plan")[3] > 60.0, "the text is one line");
    at_line(&w, &t, w.rect("md-plan")[1]);
}

#[test]
fn near_quotes_push_their_cards_down_in_the_order_of_the_quotes() {
    let h = host(plan());
    let c = ask(&h, "plan", Some("in memory"));
    let b = ask(&h, "plan", Some("every note"));
    let a = ask(&h, "plan", Some("daemon"));
    let same = ask(&h, "plan", Some("in memory"));
    let d = ask(&h, "after", Some("Backups"));
    let w = opened(&h, LANE);
    at_line(&w, &a, w.line("The daemon")[1]);
    stacked(&w, &[&a, &b, &c, &same, &d]);
    let [_, y, _, high] = w.card(&d);
    let [_, top, _, column] = w.rect("column");
    assert!(y + high <= top + column + 1.0, "the page ends before the last card");
}

#[test]
fn a_question_on_the_whole_block_is_at_its_block_after_the_quotes_in_it() {
    let h = host(plan());
    let (whole, alone) = (ask(&h, "plan", None), ask(&h, "after", None));
    let quote = ask(&h, "plan", Some("daemon"));
    let w = opened(&h, LANE);
    stacked(&w, &[&quote, &whole, &alone]);
    let h = host(plan());
    let alone = ask(&h, "after", None);
    let w = opened(&h, LANE);
    at_line(&w, &alone, w.top("top-after"));
}

#[test]
fn in_a_narrow_page_a_card_is_after_its_paragraph_and_before_the_next_one() {
    let h = host(plan());
    let (b, a) = (ask(&h, "plan", Some("an index")), ask(&h, "plan", Some("daemon")));
    let whole = ask(&h, "plan", None);
    let w = opened(&h, TIGHT);
    let order = [
        w.line("The daemon"),
        w.card(&a),
        w.line("Then it builds"),
        w.card(&b),
        w.line("The index lives"),
        w.line("A second start"),
        w.card(&whole),
        w.line("Backups"),
    ];
    for pair in order.windows(2) {
        assert!(pair[0][1] + pair[0][3] <= pair[1][1] + 0.5, "{order:?}");
    }
    let [x, _, width, _] = w.card(&a);
    assert!(x >= 0.0 && x + width <= TIGHT.0);
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn a_card_on_a_decision_is_at_the_part_with_its_words(#[case] size: (f32, f32)) {
    let mut doc = plan();
    doc.blocks.insert(1, decision());
    let h = host(doc);
    let reason = ask_part(&h, PartKind::Reason, None, "easy");
    let files = ask_part(&h, PartKind::OptionText, Some(1), "small files");
    let label = ask_part(&h, PartKind::OptionLabel, Some(0), "SQLite");
    let question = ask_part(&h, PartKind::Question, None, "index");
    let w = opened(&h, size);
    stacked(&w, &[&question, &label, &files, &reason]);
    if size == LANE {
        return at_line(&w, &question, w.top("part-question-x-store"));
    }
    let after = |key: &str, t: &ThreadId, next: &str| {
        let ([_, y, _, high], [_, top, _, h], below) = (w.rect(key), w.card(t), w.top(next));
        assert!(y + high <= top + 0.5 && top + h <= below + 0.5, "{t}: {key} {next}");
    };
    after("part-question-x-store", &question, "opt-store-0");
    after("opt-store-0", &label, "opt-store-1");
    after("opt-store-1", &files, "own-store");
    after("part-reason-x-store", &reason, "md-after");
}

#[test]
fn a_new_size_of_the_window_places_the_cards_anew() {
    let h = host(plan());
    let (a, b) = (ask(&h, "plan", Some("daemon")), ask(&h, "plan", Some("in memory")));
    let mut w = opened(&h, LANE);
    let wide = [w.card(&a), w.card(&b)];
    w.rt.set_viewport(TIGHT, 1.0);
    w.settle();
    let [_, y, _, high] = w.card(&a);
    assert!(y >= w.line("The daemon")[1] + 10.0 && y + high <= w.line("Then it builds")[1]);
    w.rt.set_viewport(LANE, 1.0);
    w.settle();
    assert_eq!([w.card(&a), w.card(&b)], wide);
}

#[test]
fn a_new_text_size_moves_the_cards_with_their_lines() {
    let long = "Many words fill many lines of this paragraph of the plan. ".repeat(20);
    let h = host(texts(&[(
        "plan",
        &format!("{long}\n\nThe index lives in memory only."),
    )]));
    let t = ask(&h, "plan", Some("in memory"));
    let mut w = opened(&h, LANE);
    let was = w.card(&t)[1];
    at_line(&w, &t, w.line("The index lives")[1]);
    w.rt.update(|s, _| s.options.look.size = folio_ui::folio_look::SIZES.last().copied());
    w.settle();
    assert!(w.card(&t)[1] > was + 10.0, "the text did not grow");
    at_line(&w, &t, w.line("The index lives")[1]);
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn after_an_edit_the_card_goes_with_its_words(#[case] size: (f32, f32)) {
    let h = host(plan());
    let t = ask(&h, "plan", Some("lives in memory"));
    let mut w = opened(&h, size);
    revise(
        &h,
        "plan",
        "A new first paragraph.\n\nThe index now lives in **memory** only.\n\nThe daemon reads every note at the start.",
    );
    w.settle();
    let line = w.line("The index now lives");
    match size == LANE {
        true => at_line(&w, &t, line[1]),
        false => {
            let [_, y, _, high] = w.card(&t);
            assert!(y >= line[1] + line[3] && y + high <= w.line("The daemon reads")[1]);
        }
    }
    // The words go to another block, and the card with them.
    revise(&h, "plan", "Nothing else is here now.");
    revise(
        &h,
        "after",
        "Backups are made at night.\n\nThe index lives in memory only.\n\nA second start builds it again.",
    );
    w.settle();
    let y = w.card(&t)[1];
    assert!(y >= w.top("md-after"), "the card stayed at the old block");
    assert_eq!(h.document().threads[0].block(), "plan", "the window alone moved it");
}

/// Parts of a host that show where they are.
struct Theirs;

impl Parts for Theirs {
    fn side(&self, _: &Window, _: Look) -> Option<El> {
        Some(el().size(180.0, 60.0).key("theirs-side"))
    }

    fn under_block(&self, _: &Window, b: &folio_core::Block, _: Look) -> Option<El> {
        Some(el().size(80.0, 30.0).key(format!("theirs-{}", b.id)))
    }
}

/// A host written before threads could stand beside their words.
struct Old(MemoryHost);

impl Host for Old {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        Host::apply(&self.0, op)
    }

    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }
}

#[test]
fn a_host_without_the_capability_keeps_the_threads_under_their_blocks() {
    let h = MemoryHost::new(plan(), Policy::standalone());
    let (a, shut) = (ask(&h, "plan", Some("daemon")), ask(&h, "plan", Some("in memory")));
    close(&h, &shut);
    let parts: Option<Box<dyn FnOnce(Window) -> Window>> = Some(Box::new(|w| w.with_parts(Theirs)));
    let w = open_over(Old(h.clone()), h, parts, LANE);
    let order = ["md-plan", "theirs-plan", "thread-t0001", "thread-t0002", "md-after"];
    for pair in order.windows(2) {
        let [_, y, _, high] = w.rect(pair[0]);
        assert!(y + high <= w.top(pair[1]) + 0.5, "{pair:?}");
    }
    let ([x, _, width, _], [side, ..]) = (w.rect("column"), w.rect("theirs-side"));
    assert!(width <= 880.0 && side >= x + width, "the side column moved");
    assert!(w.words("thread-t0002").contains("закрыто"), "a closed thread is a line");
    for key in [format!("card-{a}"), "closed-count-plan".into(), format!("quote-{a}")] {
        assert!(!w.has(&key), "{key}");
    }
}

#[rstest]
#[case::wide((1500.0, 1400.0))]
#[case::narrow(LANE)]
fn a_side_column_of_the_host_has_its_place_beside_the_cards(#[case] size: (f32, f32)) {
    let h = host(plan());
    let t = ask(&h, "plan", Some("daemon"));
    let w = open(h, Some(Box::new(|w: Window| w.with_parts(Theirs))), size);
    let ([x, _, width, _], [side, _, side_width, _]) = (w.card(&t), w.rect("theirs-side"));
    assert!(x + width <= side && side + side_width <= size.0);
    let [_, y, _, high] = w.rect("md-plan");
    assert!(y + high <= w.top("theirs-plan"));
}

#[test]
fn the_window_opens_on_a_document_and_writes_nothing() {
    let h = host(plan());
    ask(&h, "plan", Some("lives in memory"));
    revise(&h, "plan", "First.\n\nThe index now lives in memory only.");
    let (before, ops) = (h.document(), h.applied().len());
    let mut w = opened(&h, LANE);
    w.settle();
    assert_eq!((h.document(), h.applied().len()), (before, ops));
    w.host.apply(Op::person(Kind::Seen { blocks: vec![] })).unwrap();
}
