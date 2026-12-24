//! ⌘Z: the person's actions in this window, one by one from the last.

use folio_core::{CharRange, Kept, Kind, Op, Reaction, Revert, SuggestionId, SuggestionStatus};
use folio_ui::{Host, Window};
use rune::{Key, Mods};

use super::*;

fn undo(w: &mut Win) {
    w.cmd(Key::Command('z'));
}

/// The person chooses option `i` in the window.
fn pick(w: &mut Win, i: usize) {
    w.press(&format!("opt-store-{i}"));
    w.settle();
}

/// Any op, by the window itself.
fn act(w: &mut Win, kind: Kind) {
    w.rt.update(move |s: &mut Window, _| assert!(s.op(kind.clone(), None)));
    w.settle();
}

fn chosen(w: &Win) -> (Option<usize>, Option<String>, bool) {
    let doc = w.host.document();
    let d = doc.block("store").unwrap().content.decision().unwrap();
    (d.chosen, d.own.clone(), d.confirmed())
}

fn edit(block: &str, text: &str) -> Kind {
    Kind::Edit {
        block: block.into(),
        base: None,
        text: text.into(),
    }
}

/// A question on `quote` in `goal` with a suggestion.
fn suggested(h: &MemoryHost, n: u32, quote: Option<&str>, text: &str) -> SuggestionId {
    let doc = h.document();
    let goal = doc.block("goal").unwrap();
    let range = quote.map(|q| {
        let start = goal.text().find(q).unwrap();
        CharRange {
            start,
            end: start + q.len(),
        }
    });
    h.apply(Op::person(Kind::Ask {
        thread: Some(tid(n)),
        block: "goal".into(),
        range,
        text: "Why?".into(),
        kind: Default::default(),
    }))
    .unwrap();
    let id = SuggestionId::from_number(n).unwrap();
    h.apply(Op::agent(Kind::Suggest {
        thread: tid(n),
        id: Some(id.clone()),
        to: None,
        base: goal.content_version(),
        text: text.into(),
    }))
    .unwrap();
    id
}

#[test]
fn picks_and_own_answers_go_back_one_by_one() {
    // An agent that follows the file hears a confirmed choice too.
    let mut w = opened(&host().with_document_path("/notes/plan.md"));
    pick(&mut w, 0);
    pick(&mut w, 1);
    act(
        &mut w,
        Kind::Own {
            block: "store".into(),
            text: "On paper".into(),
            base: None,
        },
    );
    assert_eq!(chosen(&w).1.as_deref(), Some("On paper"));
    undo(&mut w);
    assert_eq!(chosen(&w), (Some(1), None, true));
    assert!(
        w.words("undo-note").contains(text_of("act_own")),
        "{}",
        w.words("undo-note")
    );
    undo(&mut w);
    undo(&mut w);
    assert_eq!(
        chosen(&w),
        (Some(0), None, false),
        "the agent's own choice, not confirmed"
    );
    assert!(!w.host.document().block("steps").unwrap().rewrite);
    undo(&mut w);
    assert_eq!(w.words("undo-note"), text_of("undo_empty"));
    assert_eq!(w.host.reverts().len(), 3, "an undo is not on the list itself");
}

#[test]
fn a_first_choice_goes_back_to_none() {
    let h = host();
    let mut doc = plan();
    doc.blocks[1] = decision("store", "Where do notes live?", None);
    h.set_document(doc);
    let mut w = opened(&h);
    pick(&mut w, 1);
    undo(&mut w);
    assert_eq!(chosen(&w), (None, None, false));
}

#[test]
fn an_edit_a_restore_and_a_closed_thread_go_back() {
    let h = host();
    h.set_history("goal", versions());
    suggested(&h, 1, None, "Other.");
    let mut w = opened(&h);
    act(&mut w, edit("goal", "Mine."));
    w.press("history-goal");
    w.press("version-1");
    w.press("version-restore");
    act(&mut w, Kind::CloseThread { thread: tid(1) });
    assert_eq!(body(&w, "goal"), "Keep letters together.");
    undo(&mut w);
    let doc = h.document();
    let t = doc.thread(&tid(1)).unwrap();
    assert!(!t.closed() && t.messages.len() == 1);
    undo(&mut w);
    assert_eq!(body(&w, "goal"), "Mine.");
    undo(&mut w);
    assert_eq!(body(&w, "goal"), "Keep notes together.");
}

#[test]
fn accepted_suggestions_wait_again() {
    for (quote, text, accepted) in [
        (Some("together"), "in a box", "Keep notes in a box."),
        (None, "Shorter.", "Shorter."),
    ] {
        let h = host();
        let id = suggested(&h, 1, quote, text);
        let anchor = h.document().thread(&tid(1)).unwrap().anchor.clone();
        let mut w = opened(&h);
        let accept = id.clone();
        w.rt.update(move |s: &mut Window, _| s.accept(&accept));
        w.settle();
        assert_eq!(body(&w, "goal"), accepted);
        undo(&mut w);
        assert_eq!(body(&w, "goal"), "Keep notes together.");
        let doc = h.document();
        assert_eq!(doc.suggestion(&id).unwrap().1.status, SuggestionStatus::Proposed);
        assert_eq!(doc.thread(&tid(1)).unwrap().anchor, anchor);
    }
}

#[test]
fn a_focused_field_keeps_its_own_undo() {
    let mut w = opened(&host());
    pick(&mut w, 1);
    w.press("ask-goal");
    w.type_text("Why so?");
    undo(&mut w);
    assert_eq!(chosen(&w).0, Some(1), "the choice went while the person typed");
    assert!(w.host.previews().is_empty() && !w.has("undo-panel"));
    w.rt.update(|s: &mut Window, _| assert_eq!(s.composer.as_ref().unwrap().edit.text, "", "the field undid nothing"));
    w.key(Key::Escape, Mods::default());
    w.rt.update(|_, tx| tx.blur());
    undo(&mut w);
    assert_eq!(chosen(&w).0, Some(0));
}

#[test]
fn there_is_no_redo() {
    let mut w = opened(&host());
    pick(&mut w, 1);
    undo(&mut w);
    w.shift_cmd('z');
    assert_eq!(chosen(&w).0, Some(0));
    assert_eq!(w.host.reverts().len(), 1);
}

#[test]
fn a_window_opened_again_has_nothing_to_undo_and_neither_has_another_one() {
    let h = host();
    let mut w = opened(&h);
    pick(&mut w, 1);
    let mut other = opened(&h);
    undo(&mut other);
    assert!(other.has("undo-note"));
    assert!(h.previews().is_empty());
    assert_eq!(chosen(&w).0, Some(1));
}

#[test]
fn ops_of_others_refusals_and_repeats_are_not_on_the_list() {
    let h = host();
    let mut w = opened(&h);
    agent(
        &w,
        Kind::Pick {
            block: "store".into(),
            option: 1,
            base: None,
        },
    );
    person(&w, edit("goal", "From another window."));
    w.settle();
    act(&mut w, edit("goal", "From another window."));
    w.rt.update(|s: &mut Window, _| {
        assert!(!s.op(edit("nowhere", "x"), None));
    });
    act(
        &mut w,
        Kind::Ask {
            thread: None,
            block: "goal".into(),
            range: None,
            text: "A sent message stays.".into(),
            kind: Default::default(),
        },
    );
    undo(&mut w);
    assert_eq!(w.words("undo-note"), text_of("undo_empty"));
    assert_eq!(h.document().threads.len(), 1);
}

#[test]
fn a_reaction_of_the_agent_asks_with_the_exact_result_first() {
    let h = host();
    let mut w = opened(&h);
    pick(&mut w, 1);
    let kept = Kept {
        block: "goal".into(),
        was: said("Keep notes together."),
        now: said("Keep files together."),
    };
    h.react(
        vec![
            Reaction::Working("reads the store".into()),
            Reaction::Edited("goal".into()),
        ],
        vec![kept],
    );
    undo(&mut w);
    assert!(w.words("undo-title").contains(text_of("act_pick")));
    assert!(w.words("undo-reaction-0").contains("reads the store"));
    let both = marked(&w, "compare-choice-undo-store");
    assert!(both.contains("Table") && both.contains("Folder"), "{both}");
    assert!(w.words("will-settle").contains("Steps"));
    let both = marked(&w, "compare-text-kept-goal");
    assert!(both.contains("files") && both.contains("notes"), "{both}");
    let ops = h.applied().len();
    // Cancelled: nothing is written, and the action is still there to undo.
    w.press("undo-close");
    assert!(!w.has("undo-panel"));
    assert_eq!((h.applied().len(), h.reverts().len()), (ops, 0));
    undo(&mut w);
    undo(&mut w);
    assert!(h.reverts().is_empty(), "⌘Z again is no yes");
    w.press("undo-yes");
    assert_eq!(chosen(&w).0, Some(0));
    assert_eq!(h.reverts().len(), 1);
    assert!(w.has("undo-note"));
}

#[test]
fn a_change_under_the_question_is_shown_before_the_undo() {
    let h = host();
    let mut w = opened(&h);
    act(&mut w, edit("goal", "Mine."));
    h.react(vec![Reaction::Seen], vec![]);
    undo(&mut w);
    assert!(w.has("undo-yes") && !w.has("undo-moved"));
    let mut doc = h.document();
    doc.blocks[2].depends_on = vec!["goal".into()];
    h.set_document(doc);
    w.settle();
    w.settle();
    assert!(w.has("undo-moved"), "the result is another one now");
    // The same words changed: nothing is written, and both versions are there.
    let mut doc = h.document();
    doc.blocks[0].content = Content::Text { text: "Its.".into() };
    h.set_document(doc);
    w.settle();
    w.settle();
    assert!(!w.has("undo-yes"));
    assert!(w.words("undo-why").contains(text_of("undo_over")));
    let both = marked(&w, "compare-text-undo-left");
    assert!(both.contains("Mine") && both.contains("Its"), "{both}");
    assert_eq!(body(&w, "goal"), "Its.");
}

#[test]
fn a_stopped_undo_writes_nothing_and_can_be_left_for_the_one_before() {
    let h = host();
    let mut w = opened(&h);
    pick(&mut w, 1);
    act(&mut w, edit("goal", "Mine."));
    let mut doc = h.document();
    doc.blocks[0].content = Content::Text { text: "Its.".into() };
    h.set_document(doc);
    w.settle();
    undo(&mut w);
    assert!(w.has("undo-why") && h.reverts().is_empty());
    w.press("undo-close");
    undo(&mut w);
    assert!(w.has("undo-why"), "it is still the last action");
    w.press("undo-skip");
    undo(&mut w);
    assert_eq!((body(&w, "goal").as_str(), chosen(&w).0), ("Its.", Some(0)));
}

#[test]
fn a_question_that_changed_keeps_the_choice() {
    let h = host();
    let mut w = opened(&h);
    pick(&mut w, 1);
    let mut doc = h.document();
    let Content::Decision(d) = &mut doc.blocks[1].content else {
        panic!()
    };
    d.question = "Which store?".into();
    h.set_document(doc);
    w.settle();
    undo(&mut w);
    assert!(w.words("undo-why").contains(text_of("undo_wording")));
    assert_eq!(chosen(&w).0, Some(1));
}

#[test]
fn done_is_not_undone() {
    let h = host();
    let mut w = opened(&h);
    act(&mut w, edit("goal", "Mine."));
    act(&mut w, Kind::Done { at: 5 });
    undo(&mut w);
    assert!(w.words("undo-why").contains(text_of("reverted_done")));
    assert!(h.document().done() && h.reverts().is_empty());
}

#[test]
fn a_preview_the_window_asked_for_is_about_its_own_action() {
    let h = host();
    let mut w = opened(&h);
    act(&mut w, edit("steps", "One."));
    act(&mut w, edit("goal", "Two."));
    undo(&mut w);
    let blocks: Vec<_> = h.previews().iter().map(|r| r.block().to_string()).collect();
    assert_eq!(blocks, ["goal"]);
    assert!(matches!(&h.reverts()[0].0, Revert::Undo(a) if a.block == "goal"));
    assert_eq!(body(&w, "steps"), "One.");
}
