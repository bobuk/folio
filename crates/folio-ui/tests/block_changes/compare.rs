//! The comparison opened from a mark: its words, tables and decisions, and why the block changed.

use folio_core::{Choice, Kind, MessageId, MessageKind};
use folio_ui::changes::compare::{Chunk, Comparison, Part, Words};
use folio_ui::suggest::Piece;

use super::*;

fn text(id: &str, t: &str) -> Document {
    doc(vec![text_block(id, t)])
}

/// The model the window draws for block `id`.
fn compared(was: &Document, now: &Document, id: &str) -> Comparison {
    let side = |d: &Document| d.block(id).map(Passage::of);
    Comparison::of(side(was).as_ref(), side(now).as_ref())
}

/// The pieces with their words.
fn pieces(w: &Words) -> Vec<(&str, Piece)> {
    w.pieces.iter().map(|(r, p)| (&w.line[r.clone()], *p)).collect()
}

#[test]
fn a_mark_opens_and_closes_the_words_that_went_came_and_stayed() {
    let was = doc(vec![titled("b", None, "Old title", "Keep the plan in SQLite for now.")]);
    let now = doc(vec![titled("b", None, "New title", "Keep the plan in a file for now.")]);
    let mut w = opened(&was, &now);
    assert!(!w.has("compare-b"));
    tap(&mut w, "mark-b");
    let c = compared(&was, &now, "b");
    let [Part::Heading(h), Part::Text(t)] = c.parts.as_slice() else {
        panic!("{c:?}");
    };
    let [Chunk::Words(t)] = t.as_slice() else {
        panic!("{t:?}")
    };
    assert_eq!(
        pieces(h),
        [("Old", Piece::Gone), ("New", Piece::New), (" title", Piece::Same)]
    );
    assert_eq!(
        pieces(t),
        [
            ("Keep the plan in ", Piece::Same),
            ("SQLite", Piece::Gone),
            ("a file", Piece::New),
            (" for now.", Piece::Same),
        ]
    );
    // The window draws these very lines, and the block itself stays as it is.
    assert_eq!(said(&w, "compare-heading-b"), h.line);
    assert_eq!(said(&w, "compare-text-b"), t.line);
    assert!(said(&w, "md-b").contains("Keep the plan in a file for now."));
    // It is read, and stays open until the person closes it.
    assert_eq!(unread(&w), [""; 0]);
    pass(&mut w, 3.0);
    assert!(w.has("compare-b") && w.has("mark-b") && !w.has("changes-next"));
    tap(&mut w, "mark-b");
    assert!(!w.has("compare-b") && !w.has("mark-b"));
}

#[test]
fn a_removed_block_stays_open_after_it_is_read_and_keeps_its_place() {
    let was = doc(["a", "b", "c", "d"]
        .map(|i| titled(i, None, i, &format!("Words of {i}.")))
        .to_vec());
    let now = doc(vec![was.blocks[0].clone(), was.blocks[3].clone()]);
    let mut w = opened(&was, &now);
    tap(&mut w, "gone-line-b");
    assert_eq!(unread(&w), ["c"]);
    pass(&mut w, 1.0);
    let place = |w: &Win| (w.top("block-a"), w.top("gone-b"), w.top("gone-c"), w.top("block-d"));
    let (a, b, c, d) = place(&w);
    assert!(a < b && b < c && c < d, "read, it is still before the one after it");
    assert!(said(&w, "compare-b").contains("Words of b."));
    // The block it stood behind goes too: it stays where that one was.
    let less = doc(vec![was.blocks[3].clone()]);
    let left = changes(&was, &less, "v2")
        .into_iter()
        .filter(|c| c.block != "b")
        .collect();
    w.host.set_changes(less, left);
    w.settle();
    assert!(w.top("gone-b") < w.top("block-d"));
    tap(&mut w, "compare-close-b");
    assert!(!w.has("gone-b") && w.has("gone-c"));
}

#[test]
fn an_added_block_is_shown_whole() {
    let now = doc(vec![text_block("a", "x"), text_block("n", "Every word is new.")]);
    let mut w = opened(&text("a", "x"), &now);
    tap(&mut w, "mark-n");
    let c = compared(&text("a", "x"), &now, "n");
    let [Part::Text(t)] = c.parts.as_slice() else {
        panic!("{c:?}")
    };
    assert!(matches!(&t[0], Chunk::Words(w) if pieces(w) == [("Every word is new.", Piece::New)]));
    assert_eq!(said(&w, "compare-text-n"), "Every word is new.");
}

#[test]
fn a_newer_change_opens_in_place_of_the_open_one() {
    let mut w = opened(&text("a", "one two"), &text("a", "one three"));
    tap(&mut w, "mark-a");
    let newer = changes(&text("a", "one three"), &text("a", "one four"), "v2");
    w.host.set_changes(text("a", "one four"), newer);
    w.settle();
    assert_eq!(
        said(&w, "compare-text-a"),
        "one two three",
        "the open one stays as it was read"
    );
    assert_eq!(unread(&w), ["a"]);
    tap(&mut w, "mark-a");
    assert_eq!(said(&w, "compare-text-a"), "one three four");
    assert_eq!(unread(&w), [""; 0]);
}

#[test]
fn the_cells_of_a_table_stand_in_their_columns() {
    let was = "| name | size |\n|---|---|\n| ant | 1 |\n| bee | 2 |";
    let now = "| name | kind | size |\n|---|---|---|\n| bee | wild | 3 |\n| cat | tame | 4 |";
    let mut w = opened(&text("a", was), &text("a", now));
    tap(&mut w, "mark-a");
    let c = compared(&text("a", was), &text("a", now), "a");
    let [Part::Text(t)] = c.parts.as_slice() else {
        panic!("{c:?}")
    };
    let [Chunk::Table(t)] = t.as_slice() else {
        panic!("{t:?}")
    };
    assert_eq!(t.columns, [Piece::Same, Piece::New, Piece::Same]);
    let rows: Vec<_> = t.rows.iter().map(|r| r.piece).collect();
    assert_eq!(rows, [Piece::Same, Piece::Gone, Piece::Same, Piece::New]);
    assert_eq!(pieces(&t.rows[2].cells[2]), [("2", Piece::Gone), ("3", Piece::New)]);
    // As drawn: the cells of a column start at one place, those of a row stand on one line.
    let els = w.rt.elements();
    let at = |words: &str| {
        let mine = els.iter().filter(|e| e.path.contains("compare-text-a"));
        let mut cell = mine.filter(|e| e.text.as_deref() == Some(words));
        cell.next().unwrap_or_else(|| panic!("no cell `{words}`")).rect
    };
    for column in [["name", "ant", "bee", "cat"], ["size", "1", "2 3", "4"]] {
        assert!(column.iter().all(|c| at(c)[0] == at(column[0])[0]), "{column:?}");
    }
    assert_eq!(at("kind")[0], at("wild")[0]);
    assert_eq!((at("bee")[1], at("ant")[1]), (at("2 3")[1], at("1")[1]));
    assert!(at("ant")[1] < at("bee")[1] && at("bee")[1] < at("cat")[1]);
}

#[test]
fn every_part_of_a_decision_is_compared_and_old_options_are_no_controls() {
    let was = doc(vec![decision(
        "d",
        "Where do notes live?",
        &[("files", "Plain text."), ("base", "One file.")],
        "Easy to read.",
    )]);
    let mut now = doc(vec![decision(
        "d",
        "Where do all notes live?",
        &[("files", "Plain Markdown."), ("server", "Shared by all.")],
        "Easy to share.",
    )]);
    if let Content::Decision(d) = &mut now.blocks[0].content {
        (d.recommended, d.chosen) = (Some(1), Some(1));
    }
    let mut w = opened(&was, &now);
    tap(&mut w, "mark-d");
    let said = |w: &Win, part: &str| super::said(w, &format!("compare-{part}-d"));
    assert!(said(&w, "question").contains("Where do all notes live?"));
    assert!(said(&w, "opt-0").contains("Plain text. Markdown."));
    assert!(said(&w, "options").contains("base") && said(&w, "options").contains("Shared by all."));
    assert!(said(&w, "recommended").ends_with("files server"));
    assert!(said(&w, "choice").ends_with("files server"));
    assert!(said(&w, "reason").contains("read. share."));
    let els = w.rt.elements();
    let old: Vec<_> = els
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("compare-opt-")))
        .collect();
    assert!(old.len() >= 2 && old.iter().all(|e| e.role != "radio" && !e.focusable));
    let keys: Vec<String> = old.iter().filter_map(|e| e.key.clone()).collect();
    for key in keys {
        w.press(&key);
    }
    assert_eq!(w.host.applied(), [], "a press on an old option chooses nothing");
    // The live ones still work.
    assert!(!w.disabled("opt-d-0"));
    w.press("opt-d-0");
    // After the time a second click could come in.
    w.settle();
    assert!(matches!(w.last_op().unwrap().kind, Kind::Pick { option: 0, .. }));
}

#[test]
fn words_of_a_compared_option_are_selected_with_the_pointer() {
    let of = |text| {
        doc(vec![decision(
            "d",
            "Where?",
            &[("files", text), ("base", "One file.")],
            "",
        )])
    };
    let (was, now) = (of("Plain text."), of("Plain Markdown."));
    let mut w = opened_with(changes(&was, &now, "v1"), &now, (980.0, 1400.0));
    tap(&mut w, "mark-d");
    w.settle();
    for (n, words) in [(0, "Markdown"), (1, "One file")] {
        w.drag_words(&format!("compare-opt-{n}-d"), words, 0);
        assert_eq!(w.rt.selected_text().as_deref(), Some(words));
        assert!(w.has("selection-comment"), "no comment on «{words}»");
        let at = w.middle(&format!("compare-opt-{n}-d"), words, 0);
        assert_eq!(w.menu_at(at), [text_of("comment"), text_of("copy")]);
        w.rt.resolve_popup(None).unwrap();
        w.rt.update(|_, tx| tx.clear_text_selection());
        w.double_click_at(at);
        let word = w.rt.selected_text().unwrap_or_default();
        assert!(
            !word.is_empty() && words.contains(&word),
            "a double click selected «{word}»"
        );
    }
    assert_eq!(w.host.applied(), []);
}

#[test]
fn only_other_spaces_say_so() {
    let mut w = opened(&text("a", "one\ntwo"), &text("a", "one two"));
    tap(&mut w, "mark-a");
    assert_eq!(said(&w, "compare-same-a"), text_of("compare_same"));
}

/// Block `a` changed for a choice, an instruction, a word, and for things that are gone.
fn explained() -> Win {
    let long = LINE.repeat(30);
    let where_to = decision("where", "Where do notes live?", &[("files", "x"), ("base", "y")], "");
    let was = doc(vec![text_block("a", "old"), text_block("long", &long), where_to]);
    let host = MemoryHost::new(was.clone(), Policy::standalone());
    let ask = Kind::Ask {
        thread: Some(tid(1)),
        block: "long".into(),
        range: None,
        text: "Say it shorter".into(),
        kind: MessageKind::Instruction,
    };
    for kind in [ask, Kind::CloseThread { thread: tid(1) }] {
        folio_ui::Host::apply(&host, folio_core::Op::person(kind)).unwrap();
    }
    let mut now = host.document();
    now.blocks[0].content = Content::Text { text: "new".into() };
    let message = now.threads[0].messages[0].id.clone();
    let chose = |block: &str| Reason::Decision {
        block: block.into(),
        option: None,
        choice: Choice::Option("files".into()),
    };
    let reasons = vec![
        chose("where"),
        Reason::Instruction(message),
        Reason::Text("The words were long.".into()),
        chose("removed"),
        Reason::Instruction(MessageId::new(tid(9), 1)),
    ];
    let mut w = opened_with(with_reasons(changes(&was, &now, "v1"), reasons), &now, WIDE);
    tap(&mut w, "mark-a");
    w
}

#[test]
fn the_reasons_lead_to_their_sources_while_these_are_there() {
    let mut w = explained();
    assert!(said(&w, "reason-0-a").contains("Where do notes live?") && said(&w, "reason-0-a").ends_with("files"));
    assert!(said(&w, "reason-1-a").contains("Say it shorter"));
    assert_eq!(said(&w, "reason-2-a"), "The words were long.");
    let els = w.rt.elements();
    let leads = |n: usize| {
        let key = format!("reason-{n}-a");
        els.iter().find(|e| e.key.as_deref() == Some(&key)).unwrap().focusable
    };
    assert_eq!([0, 1, 2, 3, 4].map(leads), [true, true, false, false, false]);
    assert!(said(&w, "reason-3-a").contains("files"), "what was chosen stays");
    w.press("reason-0-a");
    assert_eq!(w.focused().as_deref(), Some("decision-where"));
    assert!(w.on_page("block-where"));
    // The thread of the instruction is closed: it unfolds.
    let mut w = explained();
    let message = format!("msg-{}", MessageId::new(tid(1), 1));
    assert!(!w.has(&message));
    w.press("reason-1-a");
    assert!(w.has(&message) && w.on_page(&message));
    assert_eq!(w.host.applied(), [], "the way there changes nothing");
}
