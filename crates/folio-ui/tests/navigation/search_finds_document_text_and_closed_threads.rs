//! The search in the document's words.

use folio_core::{Content, Document, Kind, MessageId, MessageKind, Op, Policy, Report, ReportOutcome, apply};
use folio_ui::{Host, MemoryHost, sample};
use rune::{Key, Mods};

use crate::common::*;

fn find(w: &mut Win, query: &str) {
    w.cmd(Key::Command('f'));
    assert_eq!(w.focus().as_deref(), Some("search-field"));
    w.type_text(query);
}

fn count(w: &Win) -> String {
    w.words("search-count")
}

/// The match the person is on is drawn, on the part of the page they see.
fn seen(w: &Win) -> bool {
    let [_, y, _, h] = w.rect("page");
    w.rt.find("search-hit").is_some_and(|(_, at)| at > y && at < y + h)
}

/// The key of the block, message or suggestion the current match is drawn in.
fn hit_in(w: &Win, key: &str) -> bool {
    let [x, y, width, height] = w.rect(key);
    let at = w.rt.find("search-hit");
    at.is_some_and(|(a, b)| a >= x && a <= x + width && b >= y && b <= y + height)
}

/// One word in every searched text, and in places that are not searched.
fn everywhere() -> Document {
    let mut d = sample::document();
    d.meta.title = Some("Слово 1".into());
    d.tldr.decided = "слово 2".into();
    d.tldr.from_you = Some("СЛОВО 3".into());
    d.tldr.risk = Some("слово 4".into());
    d.preamble = "**сло**во 5".into();
    d.blocks[0].heading = Some("слово 6".into());
    d.blocks[0].content = Content::Text {
        text: "слово 7\n\n- `слово` 8".into(),
    };
    d.blocks[0].attrs.pairs.insert("note".into(), "слово".into());
    d.blocks[1].heading = None;
    let Content::Decision(dec) = &mut d.blocks[1].content else {
        panic!("not a decision")
    };
    dec.question = "слово 11".into();
    dec.options.truncate(2);
    dec.options[0].label = "слово 12".into();
    dec.options[0].text = "слово 13".into();
    dec.options[1].text = "слово 14".into();
    dec.own = Some("слово 15".into());
    dec.reason = "слово 16".into();
    d.blocks[2].content = Content::Text {
        text: "Пусто.".into()
    };
    d.threads[0].messages[0].text = "слово 9".into();
    d.threads[0].messages[1].text = "Так:\n\n- слово 10".into();
    d.threads[1].messages[0].text = "слово 17".into();
    d.threads[1].suggestions[0].text = "ещё слово 18".into();
    d.threads[2].messages[0].text = "Пусто.".into();
    d
}

#[test]
fn every_text_of_the_document_is_searched_in_the_order_of_the_page() {
    let mut w = navigated(everywhere(), Policy::standalone(), SIZE);
    find(&mut w, "слово");
    assert_eq!(count(&w), "1/18");
    let places = [
        "head",
        "tldr",
        "tldr",
        "tldr",
        "preamble",
        "top-goal",
        "md-goal",
        "md-goal",
        "msg-t0001.1",
        "msg-t0001.2",
        "decision-r1",
        "opt-r1-0",
        "opt-r1-0",
        "opt-r1-1",
        "own-r1",
        "options-r1",
        "msg-t0002.1",
        "diff-s0001",
    ];
    for (i, key) in places.iter().enumerate() {
        assert_eq!(count(&w), format!("{}/18", i + 1));
        assert!(hit_in(&w, key), "match {} is not in `{key}`", i + 1);
        w.key(Key::Enter, Mods::default());
    }
    assert_eq!(count(&w), "1/18", "Enter does not go round");
    w.shift(Key::Enter);
    assert_eq!(count(&w), "18/18");
}

#[test]
fn ids_and_the_words_of_the_window_are_not_searched() {
    let mut w = navigated(sample::document(), Policy::standalone(), SIZE);
    for query in ["Ты:", "Спросить", "t0001", "store"] {
        find(&mut w, query);
        assert_eq!(
            count(&w),
            folio_ui::texts::t(folio_ui::Lang::Ru, "search_none"),
            "{query}"
        );
        assert!(w.rt.find("search-hit").is_none());
        w.key(Key::Escape, Mods::default());
        assert!(!w.has("search"));
    }
}

#[test]
fn each_match_comes_into_view_and_nothing_is_marked_as_looked_at() {
    let mut w = navigated(sample::document(), Policy::standalone(), NARROW);
    find(&mut w, "О");
    let total: usize = count(&w).split('/').nth(1).unwrap().parse().unwrap();
    assert!(total > 20);
    for i in 1..=total {
        assert_eq!(count(&w), format!("{i}/{total}"));
        assert!(seen(&w), "match {i} is not in view");
        w.key(Key::Enter, Mods::default());
    }
    assert!(w.has("mark-goal") && w.has("mark-store"));
    assert!(w.host.applied().is_empty());
    assert_eq!(w.words("nav-next"), "Дальше · 3");
}

#[test]
fn a_match_in_a_closed_thread_unfolds_it_and_leaves_it_closed() {
    let close = Op::person(Kind::CloseThread { thread: tid(1) });
    let doc = apply(&sample::document(), close, &Policy::standalone())
        .unwrap()
        .document;
    let mut w = navigated(doc, Policy::standalone(), NARROW);
    assert!(!w.has("msg-t0001.2"));
    find(&mut w, "любым АГЕНТОМ");
    assert_eq!(count(&w), "1/1");
    assert!(hit_in(&w, "msg-t0001.2") && seen(&w));
    assert!(w.host.document().thread(&tid(1)).unwrap().closed());
}

#[test]
fn an_empty_query_clears_the_matches_and_escape_gives_the_focus_back() {
    let mut w = navigated(sample::document(), Policy::standalone(), SIZE);
    w.press("reply-t0003");
    w.type_text("Пишу ответ");
    find(&mut w, "а");
    assert!(w.rt.find("search-hit").is_some());
    w.key(Key::Backspace, Mods::default());
    assert_eq!(count(&w), "");
    assert!(w.rt.find("search-hit").is_none());
    // Enter in the search, with ⌘ too, sends nothing.
    w.type_text("место");
    w.key(Key::Enter, Mods::default());
    w.cmd(Key::Enter);
    assert!(w.host.applied().is_empty(), "Enter in the search sent the reply");
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("search") && w.rt.find("search-hit").is_none());
    w.type_text("!");
    assert_eq!(w.rt.state.replies[&tid(3)].text, "Пишу ответ!");
}

#[test]
fn escape_closes_the_search_also_from_another_field() {
    let mut w = navigated(sample::document(), Policy::standalone(), SIZE);
    find(&mut w, "место");
    w.press("reply-t0003");
    w.key(Key::Escape, Mods::default());
    assert!(!w.has("search"));
}

#[test]
fn the_buttons_step_through_the_matches_from_the_keyboard() {
    let mut w = navigated(sample::document(), Policy::standalone(), SIZE);
    w.press("nav-search");
    w.type_text("человек");
    assert_eq!(count(&w), "1/2");
    for key in ["search-prev", "search-next", "search-close"] {
        w.key(Key::Tab, Mods::default());
        assert_eq!(w.focus().as_deref(), Some(key));
        if key != "search-close" {
            w.key(Key::Text(" ".into()), Mods::default());
        }
        assert_eq!(count(&w), if key == "search-prev" { "2/2" } else { "1/2" });
    }
    w.shift(Key::Tab);
    assert_eq!(w.focus().as_deref(), Some("search-next"));
    w.press("search-close");
    assert!(!w.has("search"));
}

#[test]
fn a_reload_keeps_the_query_and_the_match_the_person_is_on() {
    let mut w = navigated(sample::document(), Policy::standalone(), SIZE);
    find(&mut w, "в том же месте");
    assert!(hit_in(&w, "md-store"));
    // The agent answers with the same words above, and rewrites the block before them.
    w.host
        .apply(Op::agent(Kind::Answer {
            thread: tid(3),
            to: Some(MessageId::new(tid(3), 1)),
            text: "Прямо там.".into(),
        }))
        .unwrap();
    let mut doc = w.host.document();
    doc.blocks[0].content = Content::Text {
        text: "Да, в том же месте.".into(),
    };
    let Content::Text { text } = &mut doc.blocks[2].content else {
        panic!("not a text")
    };
    text.insert_str(0, "Коротко: в том же месте, где код. ");
    w.host.set_document(doc);
    w.settle();
    assert_eq!(count(&w), "3/3", "not on the words the person was on");
    assert_eq!(w.focus().as_deref(), Some("search-field"));
    // Its block moves up: the match goes with it.
    let mut doc = w.host.document();
    doc.blocks.rotate_right(1);
    w.host.set_document(doc);
    w.settle();
    assert_eq!(count(&w), "2/3");
    assert!(hit_in(&w, "md-store"));
    // Its block goes: the next match after it, in another block.
    let mut doc = w.host.document();
    doc.blocks.remove(0);
    w.host.set_document(doc);
    w.settle();
    assert_eq!(count(&w), "1/1");
    assert!(hit_in(&w, "md-goal"));
}

#[test]
fn a_match_in_a_block_being_edited_leads_to_its_field() {
    let mut w = navigated(sample::document(), Policy::standalone(), NARROW);
    w.rt.update(|s, tx| assert!(s.open_editor("store", folio_ui::Writes::Text, tx)));
    w.settle();
    w.type_text("Моё. ");
    let typed = w.rt.state.editor.as_ref().unwrap().edit.text.clone();
    w.wheel(20_000.0);
    find(&mut w, "Документ живёт");
    assert_eq!(count(&w), "1/1");
    assert!(w.on_page("edit-field"));
    assert_eq!(w.rt.state.editor.as_ref().unwrap().edit.text, typed);
}

#[test]
fn a_report_on_an_instruction_is_found_where_the_window_draws_it() {
    let p = Policy::standalone();
    let id = MessageId::new(tid(3), 1);
    let order = Op::person(Kind::SetKind {
        message: id.clone(),
        kind: MessageKind::Instruction,
    });
    let report = Op::agent(Kind::Report {
        message: id,
        activation: 1,
        report: Report {
            outcome: ReportOutcome::Completed,
            text: "Перенёс **кавычки**.".into(),
        },
    });
    let mut d = apply(&sample::document(), order, &p).unwrap().document;
    d = apply(&d, report, &p).unwrap().document;
    let host = MemoryHost::new(d.clone(), p).with_navigation().with_instructions();
    let mut w = open(host, None, NARROW);
    find(&mut w, "перенёс кавычки");
    assert_eq!(count(&w), "1/1");
    assert!(hit_in(&w, "report-t0003.1-1") && seen(&w));
    // A host with no instructions draws no report, so there is nothing to go to.
    let mut w = navigated(d, p, NARROW);
    find(&mut w, "перенёс кавычки");
    assert_eq!(count(&w), text_of("search_none"));
}

/// The sample with these threads closed.
fn closed(threads: &[u32]) -> Document {
    threads.iter().fold(sample::document(), |d, n| {
        let close = Op::person(Kind::CloseThread { thread: tid(*n) });
        apply(&d, close, &Policy::standalone()).unwrap().document
    })
}

fn stays_closed(w: &Win, n: u32) -> bool {
    w.host.document().thread(&tid(n)).unwrap().closed()
}

#[test]
fn a_reload_that_moves_the_search_into_a_closed_thread_unfolds_it() {
    let mut doc = closed(&[1]);
    doc.blocks[0].heading = Some("Любым путём".into());
    let mut w = navigated(doc.clone(), Policy::standalone(), SIZE);
    find(&mut w, "любым");
    assert_eq!(count(&w), "1/2");
    assert!(hit_in(&w, "top-goal") && !w.has("msg-t0001.2"));
    doc.blocks[0].heading = None;
    w.host.set_document(doc);
    w.settle();
    assert_eq!(count(&w), "1/1");
    assert!(hit_in(&w, "msg-t0001.2"));
    assert!(stays_closed(&w, 1));
    assert_eq!(w.focus().as_deref(), Some("search-field"));
}

#[test]
fn a_reload_that_closes_the_thread_of_the_match_keeps_it_unfolded() {
    let mut w = navigated(sample::document(), Policy::standalone(), SIZE);
    find(&mut w, "любым агентом");
    assert!(hit_in(&w, "msg-t0001.2"));
    person(&w, Kind::CloseThread { thread: tid(1) });
    w.settle();
    assert_eq!(count(&w), "1/1");
    assert!(hit_in(&w, "msg-t0001.2"));
    assert!(stays_closed(&w, 1));
}

#[test]
fn a_reload_that_brings_the_first_match_in_a_closed_thread_unfolds_it() {
    let mut doc = closed(&[1]);
    let mut w = navigated(doc.clone(), Policy::standalone(), SIZE);
    find(&mut w, "зебра");
    assert_eq!(count(&w), text_of("search_none"));
    doc.threads[0].messages[1].text = "Это знает только зебра.".into();
    w.host.set_document(doc);
    w.settle();
    assert_eq!(count(&w), "1/1");
    assert!(hit_in(&w, "msg-t0001.2"));
    assert!(stays_closed(&w, 1));
}

#[test]
fn a_thread_folded_by_hand_over_the_match_stays_folded_after_a_reload() {
    let doc = closed(&[1]);
    let host = MemoryHost::new(doc.clone(), Policy::standalone());
    let mut w = open(host.with_navigation().with_threads_beside(), None, NARROW);
    find(&mut w, "любым агентом");
    assert!(hit_in(&w, "msg-t0001.2"));
    w.press("closed-count-goal");
    assert!(!w.has("msg-t0001.2"));
    w.wheel(-150.0);
    w.cmd(Key::Command('f'));
    let top = w.top("top-goal");
    let mut next = doc;
    next.blocks[2].heading = Some("Где он живёт".into());
    w.host.set_document(next);
    w.settle();
    assert_eq!(count(&w), "1/1");
    assert!(!w.has("msg-t0001.2"), "the reload unfolded it again");
    assert_eq!(w.top("top-goal"), top, "the page scrolled");
    assert_eq!(w.focus().as_deref(), Some("search-field"));
}

#[test]
fn a_thread_the_person_closes_over_the_match_folds() {
    let mut w = navigated(sample::document(), Policy::standalone(), SIZE);
    find(&mut w, "любым агентом");
    w.press("close_thread-t0001");
    w.settle();
    assert!(stays_closed(&w, 1));
    assert!(!w.has("msg-t0001.2"));
}
