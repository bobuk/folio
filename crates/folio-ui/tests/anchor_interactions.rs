//! What the person does with threads beside their words (SPEC §7): the pointer on a card and on
//! the words, the closed threads of a block, a thread anchored again, and a suggestion whose words
//! moved. Real pointer events over the headless window.

mod common;

use common::beside::*;
use common::*;
use folio_core::{Document, Found, Kind, MessageKind, Op, PartKind, SuggestionId, SuggestionStatus, Thread, ThreadId};
use folio_ui::{Host, MemoryHost};
use rstest::rstest;
use rune::Key;

/// The threads whose cards are lit now.
fn lit(w: &Win) -> Vec<String> {
    let els = w.rt.elements();
    let keys = els.iter().filter_map(|e| e.key.as_deref());
    let mut all: Vec<String> = keys.filter_map(|k| k.strip_prefix("lit-")).map(str::to_owned).collect();
    all.sort();
    all
}

/// Moves the pointer; the second frame draws what the first one read.
fn point(w: &mut Win, (x, y): (f32, f32)) {
    w.rt.pointer_move(x, y);
    w.settle();
    w.settle();
}

fn center([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

/// The colours of a block's words as drawn.
fn picture(w: &mut Win, key: &str) -> Vec<u8> {
    w.rt.capture_subtree_pixels(key).unwrap().rgba().to_vec()
}

fn thread(h: &MemoryHost, t: &ThreadId) -> Thread {
    h.document().thread(t).unwrap().clone()
}

fn names(all: &[&ThreadId]) -> Vec<String> {
    let mut all: Vec<String> = all.iter().map(|t| t.to_string()).collect();
    all.sort();
    all
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn the_pointer_on_a_card_shows_its_words_and_no_others(#[case] size: (f32, f32)) {
    let h = host(plan());
    let (a, b) = (ask(&h, "plan", Some("daemon")), ask(&h, "after", Some("night")));
    let mut w = opened(&h, size);
    let quote = |t: &ThreadId| format!("quote-{t}");
    let (clean, other) = (picture(&mut w, "md-plan"), picture(&mut w, "md-after"));
    assert!(w.has(&quote(&a)) && w.has(&quote(&b)));
    let at = center(w.card(&a));
    point(&mut w, at);
    assert_eq!(lit(&w), names(&[&a]));
    if size == LANE {
        assert!(picture(&mut w, "md-plan") != clean, "the words are not painted");
    }
    assert!(
        picture(&mut w, "md-after") == other,
        "the words of another thread are painted"
    );
    point(&mut w, (2.0, 2.0));
    assert!(lit(&w).is_empty());
    assert!(picture(&mut w, "md-plan") == clean, "the words stay painted");
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn the_pointer_on_words_shows_the_cards_of_all_their_threads(#[case] size: (f32, f32)) {
    let h = host(plan());
    let near = ask(&h, "plan", Some("every note"));
    let over = ask(&h, "plan", Some("reads every note at"));
    let far = ask(&h, "plan", Some("in memory"));
    let mut w = opened(&h, size);
    let at = w.middle("md-plan", "every", 0);
    point(&mut w, at);
    assert_eq!(lit(&w), names(&[&near, &over]));
    let at = w.middle("md-plan", "reads", 0);
    point(&mut w, at);
    assert_eq!(lit(&w), names(&[&over]));
    let at = w.middle("md-plan", "memory", 0);
    point(&mut w, at);
    assert_eq!(lit(&w), names(&[&far]));
    // Words with no question, in the same block.
    let at = w.middle("md-plan", "second", 0);
    point(&mut w, at);
    assert!(lit(&w).is_empty());
    // Out of the text in one move, faster than the window reads the place.
    let (x, y) = w.middle("md-plan", "memory", 0);
    w.rt.pointer_move(x, y);
    w.rt.pointer_move(2.0, 2.0);
    w.settle();
    w.settle();
    assert!(lit(&w).is_empty());
}

#[test]
fn a_part_of_a_decision_and_its_card_show_each_other() {
    let mut doc = plan();
    doc.blocks.insert(1, decision());
    let h = host(doc);
    let t = ask_part(&h, PartKind::OptionText, Some(1), "small files");
    let mut w = opened(&h, LANE);
    let at = w.middle("part-option_text-1-store", "small", 0);
    point(&mut w, at);
    assert_eq!(lit(&w), names(&[&t]));
    point(&mut w, (2.0, 2.0));
    assert!(lit(&w).is_empty());
    let at = center(w.card(&t));
    point(&mut w, at);
    assert_eq!(lit(&w), names(&[&t]));
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn closed_threads_are_a_count_that_opens_their_history(#[case] size: (f32, f32)) {
    let h = host(plan());
    let all = ["daemon", "in memory", "index"].map(|q| ask(&h, "plan", Some(q)));
    let whole = ask(&h, "plan", None);
    let mut w = opened(&h, size);
    assert!(!w.has("closed-plan"));
    for t in [&all[0], &all[1]] {
        w.press(&format!("close_thread-{t}"));
        assert!(thread(&h, t).closed(), "{t}");
    }
    close(&h, &whole);
    w.settle();
    // No card, no line and no paint for them; the open one stays.
    for t in [&all[0], &all[1], &whole] {
        for key in ["card", "thread", "quote"] {
            assert!(!w.has(&format!("{key}-{t}")), "{key} of {t}");
        }
    }
    assert!(w.has(&format!("card-{}", all[2])));
    assert_eq!(w.words("closed-count-plan"), "Закрытые ветки: 3");
    assert!(!w.has("closed-after"), "a block with none has no count");
    assert!(w.top("closed-plan") > w.top("md-plan") && w.top("closed-plan") < w.top("md-after"));

    w.press("closed-count-plan");
    for t in [&all[0], &all[1], &whole] {
        assert!(w.words(&format!("thread-{t}")).contains("Why?"), "{t}");
    }
    let shown = w.words("history-plan");
    assert!(
        shown.contains("«daemon»") && shown.contains(text_of("whole_block")),
        "{shown}"
    );

    w.press(&format!("reopen_thread-{}", all[0]));
    assert!(!thread(&h, &all[0]).closed());
    assert!(w.has(&format!("card-{}", all[0])) && w.has(&format!("quote-{}", all[0])));
    assert_eq!(w.words("closed-count-plan"), "Закрытые ветки: 2");
    w.press(&format!("reopen_thread-{whole}"));
    assert!(w.has(&format!("card-{whole}")));
    w.press("closed-count-plan");
    assert!(!w.has("history-plan"));
    assert_eq!(w.words("closed-count-plan"), "Закрытые ветки: 1");
}

#[test]
fn a_closed_thread_with_an_open_instruction_says_so_at_its_block() {
    let h = host(plan()).with_instructions();
    h.apply(Op::person(Kind::Ask {
        thread: None,
        block: "plan".into(),
        range: None,
        text: "Name the file.".into(),
        kind: MessageKind::Instruction,
    }))
    .unwrap();
    close(&h, &tid(1));
    let mut w = opened(&h, LANE);
    assert_eq!(w.words("closed-open-plan"), "открытых инструкций: 1");
    w.press("closed-count-plan");
    assert!(w.words("history-plan").contains("Name the file."));
    assert!(w.has("instructions-left"));
}

#[test]
fn a_way_to_a_closed_thread_opens_it_alone() {
    let h = host(plan()).with_navigation();
    let (a, b) = (ask(&h, "plan", Some("daemon")), ask(&h, "plan", Some("in memory")));
    h.apply(Op::agent(Kind::Answer {
        thread: b.clone(),
        to: None,
        text: "Only the zebra knows.".into(),
    }))
    .unwrap();
    for t in [&a, &b] {
        close(&h, t);
    }
    let mut w = opened(&h, LANE);
    w.cmd(Key::Command('f'));
    w.type_text("zebra");
    w.key(Key::Enter, Default::default());
    assert!(w.has(&format!("thread-{b}")) && !w.has(&format!("thread-{a}")));
    assert!(thread(&h, &b).closed());
}

/// The agent proposes `words` for the block of `t` as it reads now.
fn suggest(h: &MemoryHost, t: &ThreadId, words: &str) {
    let d = h.document();
    let block = d.block(d.thread(t).unwrap().block()).unwrap();
    h.apply(Op::agent(Kind::Suggest {
        id: None,
        thread: t.clone(),
        to: None,
        text: words.into(),
        base: block.content_version(),
    }))
    .unwrap();
}

/// Two places read the same, so the question on one of them has no certain place.
fn doubled() -> (MemoryHost, ThreadId) {
    let mut doc = texts(&[
        ("plan", "Keep the notes in files."),
        ("after", "Backups are made at night."),
    ]);
    doc.blocks.push(decision());
    let h = host(doc);
    let t = ask(&h, "plan", Some("notes"));
    h.apply(Op::agent(Kind::Answer {
        thread: t.clone(),
        to: None,
        text: "They are small.".into(),
    }))
    .unwrap();
    suggest(&h, &t, "all notes");
    revise(&h, "plan", "Many notes, old notes.");
    (h, t)
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn a_thread_with_no_certain_place_stays_at_its_block_with_the_reason(#[case] size: (f32, f32)) {
    let (h, t) = doubled();
    let mut w = opened(&h, size);
    assert!(!w.has(&format!("quote-{t}")), "it paints no words");
    let card = w.words(&format!("card-{t}"));
    assert!(card.contains("«notes»") && card.contains("2 раза"), "{card}");
    assert!(w.card(&t)[1] < w.top("md-after"), "it is not at its block");
    revise(&h, "plan", "Something else.");
    w.settle();
    let card = w.words(&format!("card-{t}"));
    assert!(
        card.contains("«notes»") && card.contains(text_of("why_orphaned")),
        "{card}"
    );
    // A thread with a certain place has no such button.
    let sure = ask(&h, "after", Some("Backups"));
    w.settle();
    assert!(w.has(&format!("reattach-{t}")) && !w.has(&format!("reattach-{sure}")));
}

#[test]
fn a_cancelled_choice_changes_nothing() {
    let (h, t) = doubled();
    let mut w = opened(&h, LANE);
    let (was, ops) = (h.document(), h.applied().len());
    w.press(&format!("reattach-{t}"));
    assert!(w.has(&format!("reattach-hint-{t}")));
    // The words are for the thread: the right button offers no comment on them.
    w.drag_words("md-after", "Backups", 0);
    let at = w.middle("md-after", "Backups", 0);
    assert_eq!(w.menu_at(at), [text_of("copy")]);
    w.rt.resolve_popup(None).unwrap();
    w.press("reattach-cancel");
    w.press(&format!("reattach-{t}"));
    w.press(&format!("reattach-stop-{t}"));
    assert!(w.has(&format!("reattach-{t}")));
    // A selection asks a question again.
    w.pick_words("md-after", "Backups", 0);
    assert!(w.has("ask-pop") && !w.has("reattach-pop"));
    w.press("ask-cancel");

    for by_key in [false, true] {
        w.press(&format!("reattach-{t}"));
        w.pick_words("md-after", "Backups", 0);
        assert_eq!(w.words("reattach-now"), "«Backups»");
        assert!(!w.has("ask-pop"));
        match by_key {
            true => w.key(Key::Escape, Default::default()),
            false => w.press("reattach-cancel"),
        }
        assert!(!w.has("reattach-pop"));
    }
    assert_eq!((h.document(), h.applied().len()), (was, ops));
}

/// The quote of the thread, and what its anchor finds.
fn place(d: &Document, t: &ThreadId) -> (String, Found) {
    let t = d.thread(t).unwrap();
    (t.anchor.quote.clone(), d.find(&t.anchor))
}

#[rstest]
#[case::same_block(LANE, "md-plan", "old notes", "plan")]
#[case::another_block(LANE, "md-after", "at night", "after")]
#[case::another_block_in_a_narrow_page(TIGHT, "md-after", "at night", "after")]
#[case::a_part_of_a_decision(LANE, "part-option_text-1-store", "small files", "store")]
#[case::the_question_of_a_decision(TIGHT, "part-question-x-store", "index", "store")]
fn confirmed_words_take_the_thread_with_all_it_has(
    #[case] size: (f32, f32),
    #[case] key: &str,
    #[case] words: &str,
    #[case] block: &str,
) {
    let (h, t) = doubled();
    let mut w = opened(&h, size);
    let was = thread(&h, &t);
    w.press(&format!("reattach-{t}"));
    w.pick_words(key, words, 0);
    assert_eq!(w.words("reattach-was"), "«notes»");
    assert_eq!(thread(&h, &t), was, "nothing is written before the answer");
    w.press("reattach-confirm");
    let d = h.document();
    let (quote, found) = place(&d, &t);
    assert_eq!((quote.as_str(), found.block()), (words, Some(block)));
    let now = thread(&h, &t);
    assert_eq!((&now.id, &now.messages, now.state), (&was.id, &was.messages, was.state));
    assert_eq!(now.suggestions.len(), 1);
    assert_eq!(now.suggestions[0].id, was.suggestions[0].id);
    assert!(!w.has("reattach-pop") && !w.has(&format!("reattach-{t}")));
    assert!(w.has(&format!("quote-{t}")));
    let sg: SuggestionId = now.suggestions[0].id.clone();
    assert!(w.disabled(&format!("accept-{sg}")), "the old suggestion came back");
}

#[rstest]
#[case::the_text_of_the_block("md-after", "at night", "after")]
#[case::the_part("part-reason-x-store", "easy", "store")]
fn an_edit_after_the_selection_refuses_it_and_the_person_selects_again(
    #[case] key: &str,
    #[case] words: &str,
    #[case] block: &str,
) {
    let (h, t) = doubled();
    let mut w = opened(&h, LANE);
    let was = thread(&h, &t);
    w.press(&format!("reattach-{t}"));
    w.pick_words(key, words, 0);
    match block {
        "after" => revise(&h, "after", "Copies are made at night, then at noon."),
        _ => {
            let d = h.document();
            let b = d.block("store").unwrap();
            let mut new = b.content.decision().unwrap().clone();
            new.reason = "Copying is simple.".into();
            h.apply(Op::agent(Kind::Revise {
                block: "store".into(),
                base: b.content_version(),
                content: folio_core::Content::Decision(new),
                depends_on: None,
                heading: None,
            }))
            .unwrap();
        }
    }
    w.settle();
    w.press("reattach-confirm");
    assert_eq!(thread(&h, &t), was);
    assert_eq!(w.words("reattach-refused"), text_of("reattach_changed"));
    let (key, words) = match block {
        "after" => (key, "at noon"),
        _ => (key, "simple"),
    };
    w.pick_words(key, words, 0);
    w.press("reattach-confirm");
    assert_eq!(place(&h.document(), &t).0, words);
}

#[test]
fn words_that_say_no_one_place_are_not_taken() {
    let (h, t) = doubled();
    revise(
        &h,
        "after",
        "kk aaaaaaaa bbbbbbbb cccccccc kk aaaaaaaa bbbbbbbb cccccccc kk aaaaaaaa bbbbbbbb cccccccc kk",
    );
    let mut w = opened(&h, LANE);
    w.press(&format!("reattach-{t}"));
    // Over two blocks, and over two parts of a decision.
    let (from, to) = (w.ends("md-plan", "Many", 0).0, w.ends("md-after", "bbbbbbbb", 0).1);
    w.drag(from, to);
    assert_eq!(w.words("reattach-refused"), text_of("reattach_one"));
    let from = w.ends("part-question-x-store", "Where", 0).0;
    let to = w.ends("part-reason-x-store", "easy", 0).1;
    w.drag(from, to);
    assert_eq!(w.words("reattach-refused"), text_of("one_part"));
    assert!(!w.has("reattach-confirm"));
    assert!(place(&h.document(), &t).1.uncertain());
}

/// The button of the only suggestion, and why it does not work.
fn gate(w: &Win) -> (bool, String) {
    let why = if w.has("why-s0001") {
        w.words("why-s0001")
    } else {
        String::new()
    };
    (w.disabled("accept-s0001"), why)
}

#[test]
fn a_suggestion_replaces_the_words_where_they_are_now_and_nothing_else() {
    let h = host(texts(&[("plan", "The first line.\n\nThe index lives in memory only.")]));
    let t = ask(&h, "plan", Some("in memory"));
    revise(
        &h,
        "plan",
        "A new line in between.\n\nThe index lives in memory only.\n\nThe first line.",
    );
    suggest(&h, &t, "on disk");
    let mut w = opened(&h, LANE);
    assert_eq!(gate(&w), (false, String::new()));
    assert!(w.words("diff-s0001").contains("in memory"));
    w.press("accept-s0001");
    assert_eq!(
        h.document().block("plan").unwrap().text(),
        "A new line in between.\n\nThe index lives on disk only.\n\nThe first line."
    );
}

#[test]
fn a_suggestion_with_no_certain_or_no_current_place_is_disabled_with_the_reason() {
    let (h, t) = doubled();
    let mut w = opened(&h, LANE);
    assert_eq!(
        gate(&w),
        (true, text_of("why_stale").into()),
        "the text changed after it"
    );
    // One made on the text of now, for words that are there twice.
    suggest(&h, &t, "pages");
    w.settle();
    assert!(w.disabled("accept-s0002") && w.words("why-s0002").contains("2 раза"));
    let was = h.document();
    let base = was.block("plan").unwrap().content_version();
    let accept = |id: &str| {
        Op::person(Kind::Accept {
            suggestion: id.parse().unwrap(),
            base,
        })
    };
    assert_eq!(h.apply(accept("s0002")).unwrap_err().rule(), "suggestion.anchor");
    assert_eq!(h.document(), was, "the refused op changed the document");
}

#[test]
fn a_thread_that_moved_never_brings_its_old_suggestion_back() {
    // Both blocks have the same words, so they have the same version when the ids do not count.
    let line = "The index lives in memory only, and a start builds it again.";
    let h = host(texts(&[("plan", line), ("after", "Nothing here yet.")]));
    let t = ask(&h, "plan", Some("in memory"));
    let base = h.document().block("plan").unwrap().content_version();
    suggest(&h, &t, "on disk");
    revise(&h, "plan", "This part is empty.");
    revise(&h, "after", line);
    assert_eq!(h.document().block("after").unwrap().content_version(), base);
    let mut w = opened(&h, LANE);
    assert_eq!(w.rt.state.snap.document.threads[0].block(), "after");
    assert_eq!(gate(&w), (true, text_of("why_stale").into()));
    w.press("accept-s0001");
    assert_eq!(h.document().block("after").unwrap().text(), line);
    let accept = Op::person(Kind::Accept {
        suggestion: "s0001".parse().unwrap(),
        base,
    });
    assert!(h.apply(accept).is_err(), "the core takes it");
    assert_ne!(thread(&h, &t).suggestions[0].status, SuggestionStatus::Accepted);
}

#[test]
fn a_question_on_words_between_the_cards_is_on_those_words() {
    let h = host(plan());
    ask(&h, "plan", Some("daemon"));
    let mut w = opened(&h, TIGHT);
    // The same words stand in two paragraphs; the second one is picked.
    w.pick_words("md-plan", "index", 1);
    w.write("where?");
    w.cmd(Key::Enter);
    let d = h.document();
    let t = d.threads.iter().find(|t| t.id == tid(2)).unwrap();
    let text = d.block("plan").unwrap().text();
    assert_eq!(t.anchor.quote, "index");
    assert_eq!(t.anchor.start, text[..text.rfind("index").unwrap()].chars().count());
}
