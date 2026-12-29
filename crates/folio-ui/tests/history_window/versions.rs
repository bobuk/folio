//! The list of versions under a block, the comparison and the restore.

use folio_core::{ActionKind, Choice, Kind, MessageKind, Reason, Revert};
use folio_ui::{Host, Lang, texts};
use rstest::rstest;

use super::*;

fn with_versions() -> (MemoryHost, Win) {
    let h = host();
    h.set_history("goal", versions());
    let mut w = opened(&h);
    w.press("history-goal");
    (h, w)
}

#[test]
fn the_versions_stand_the_newest_first_with_time_author_and_cause() {
    let (_, w) = with_versions();
    assert!(w.top("version-3") < w.top("version-2") && w.top("version-2") < w.top("version-1"));
    let first = w.words("version-3");
    assert!(
        first.contains("2026-03-01 00:03") && first.contains(text_of("history_agent")),
        "{first}"
    );
    assert!(
        first.contains(text_of("version_current")) && first.contains(text_of("cause_written")),
        "{first}"
    );
    let found = w.words("version-2");
    assert!(
        found.contains(text_of("history_unknown")) && found.contains(text_of("cause_found")),
        "{found}"
    );
    assert!(found.contains("2026-03-01 00:02"), "{found}");
    assert!(w.words("version-1").contains(text_of("history_you")));
    assert!(!w.has("history-panel-store"), "one history at a time");
}

#[test]
fn the_control_is_on_every_block_and_opens_one_history() {
    let (_, mut w) = with_versions();
    for b in ["goal", "store", "steps"] {
        assert!(w.has(&format!("history-{b}")), "{b}");
        assert!(w.has(&format!("ask-{b}")), "{b}");
    }
    w.press("history-steps");
    assert!(w.has("history-none"), "nothing was saved for it yet");
    assert!(!w.has("version-3"));
    w.press("history-steps");
    assert!(!w.has("history-panel"));
}

#[test]
fn each_version_shows_both_sides_and_looking_changes_nothing() {
    let h = host();
    h.set_history("goal", versions());
    let unread = folio_core::BlockChange {
        block: "steps".into(),
        kind: folio_core::ChangeKind::Changed,
        version: "v1".into(),
        before: said("Write."),
        now: said("Write the reader."),
        after: None,
        reasons: vec![],
    };
    h.set_changes(plan(), vec![unread.clone()]);
    let mut w = opened(&h);
    // Nothing on the page counts as read while another window is the active one.
    w.rt.window_focus(false);
    let before = h.document();
    w.press("history-goal");
    w.press("version-1");
    let both = marked(&w, "compare-text-version-goal");
    assert!(both.contains("letters") && both.contains("notes"), "{both}");
    w.press("version-2");
    let both = marked(&w, "compare-text-version-goal");
    assert!(both.contains("in a box") && both.contains("together"), "{both}");
    assert!(w.has("version-restore"));
    w.press("version-3");
    assert!(w.has("version-same") && !w.has("version-restore"));
    w.press("version-3");
    assert!(!w.has("version-view"), "the same version again closes its comparison");
    let asked: Vec<u64> = h
        .previews()
        .iter()
        .map(|r| match r {
            Revert::Restore { version, .. } => *version,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(asked, [1, 2, 3]);
    assert!(h.applied().is_empty() && h.reverts().is_empty());
    assert_eq!(h.document(), before);
    assert_eq!(h.changes(), Some(Ok(vec![unread])));
}

#[test]
fn a_restore_does_what_the_comparison_showed() {
    let (h, mut w) = with_versions();
    w.press("version-1");
    w.press("version-restore");
    assert_eq!(body(&w, "goal"), "Keep letters together.");
    let [(r, seen)] = &h.reverts()[..] else {
        panic!("{:?}", h.reverts())
    };
    assert!(matches!(r, Revert::Restore { block, version: 1 } if block == "goal"));
    assert_eq!(seen.blocks[0].then, said("Keep letters together.").unwrap());
    assert!(matches!(w.last_op().unwrap().kind, Kind::Restore { version: 1, .. }));
    assert!(!w.has("version-view") && w.has("history-panel"));
}

#[test]
fn a_block_that_changed_while_the_person_looked_is_compared_again() {
    let (h, mut w) = with_versions();
    w.press("version-1");
    let mut doc = h.document();
    doc.blocks[0].content = Content::Text {
        text: "Keep everything.".into(),
    };
    h.set_document(doc);
    w.settle();
    w.settle();
    assert!(w.has("version-moved"));
    let both = marked(&w, "compare-text-version-goal");
    assert!(both.contains("everything"), "{both}");
    assert!(h.applied().is_empty());
    w.press("version-restore");
    assert_eq!(body(&w, "goal"), "Keep letters together.");
}

#[test]
fn a_restored_decision_says_that_it_waits_and_what_follows_it() {
    let h = host();
    let mut other = decision("store", "Which store?", Some(1));
    other.heading = Some("Store".into());
    let history = BlockHistory {
        versions: vec![version(1, Writer::Agent, Cause::First, Some(Passage::of(&other)))],
        ..BlockHistory::default()
    };
    h.set_history("store", history);
    let mut w = opened(&h);
    person(
        &w,
        Kind::Pick {
            block: "store".into(),
            option: 0,
            base: None,
        },
    );
    w.settle();
    w.press("history-store");
    w.press("version-1");
    assert!(w.has("will-unconfirm"));
    assert!(w.words("will-rewrite").contains("Steps"), "{}", w.words("will-rewrite"));
    assert!(w.has("compare-question-version-store") && w.has("compare-choice-version-store"));
    w.press("version-restore");
    let doc = h.document();
    let d = doc.block("store").unwrap().content.decision().unwrap();
    assert_eq!(
        (d.question.as_str(), d.chosen, d.confirmed()),
        ("Which store?", Some(1), false)
    );
    assert!(doc.block("steps").unwrap().rewrite);
}

#[rstest]
#[case::question(MessageKind::Question, "why_thread")]
#[case::instruction(MessageKind::Instruction, "why_instruction")]
fn the_cause_leads_to_the_decision_and_to_the_thread(#[case] kind: MessageKind, #[case] says: &'static str) {
    let h = host();
    let t = tid(1);
    h.apply(folio_core::Op::person(Kind::Ask {
        thread: None,
        block: "steps".into(),
        range: None,
        text: "Which reader?".into(),
        kind,
    }))
    .unwrap();
    let mut chosen = version(2, Writer::Agent, Cause::Written, said("Keep files."));
    chosen.reasons = vec![Reason::Decision {
        block: "store".into(),
        option: None,
        choice: Choice::Option("Table".into()),
    }];
    let accepted = Cause::Accepted {
        thread: t.clone(),
        suggestion: folio_core::SuggestionId::from_number(1).unwrap(),
    };
    let accepted = version(1, Writer::Person, accepted, said("Keep."));
    let history = BlockHistory {
        versions: vec![chosen, accepted],
        ..BlockHistory::default()
    };
    h.set_history("goal", history);
    let mut w = open(h, None, WIDE);
    w.press("history-goal");
    assert!(w.words("version-why-0-2").contains("Table"));
    w.press("version-why-0-2");
    let at = w.focused().unwrap();
    assert!(at.contains("store"), "{at}");
    let want = text_of(says).replace("{what}", "Which reader?");
    assert_eq!(w.words("version-thread-1").trim(), want);
    w.press("version-thread-1");
    let at = w.focused().unwrap();
    assert!(at.contains("t0001"), "{at}");
}

#[test]
fn what_is_missing_or_could_not_be_saved_is_said() {
    let h = host();
    let mut all = versions();
    all.versions[1].words = None;
    all.versions[0].cause = Cause::Undone {
        action: ActionKind::Pick,
        event: 4,
    };
    all.dropped = true;
    all.damaged = 2;
    all.unsaved = Some("the disk is full".into());
    h.set_history("goal", all);
    let mut w = opened(&h);
    w.press("history-goal");
    // A version without its words opens nothing, and what it says can be selected.
    w.press("version-2");
    assert!(w.has("version-lost-2") && !w.has("version-view"));
    let lost = text_of("version_lost");
    w.drag_words("version-lost-2", lost, 0);
    assert_eq!(w.rt.selected_text().as_deref(), Some(lost));
    let at = w.middle("version-lost-2", lost, 0);
    assert_eq!(w.menu_at(at), [text_of("copy")]);
    w.rt.resolve_popup(None).unwrap();
    w.rt.update(|_, tx| tx.clear_text_selection());
    w.double_click_at(at);
    let word = w.rt.selected_text().unwrap_or_default();
    assert!(
        !word.is_empty() && lost.contains(&word),
        "a double click selected «{word}»"
    );
    assert!(w.has("history-dropped"));
    assert!(w.words("history-damaged").contains('2'));
    assert!(w.words("history-trouble").contains("the disk is full"));
    assert!(
        w.words("version-3").contains(text_of("act_pick")),
        "{}",
        w.words("version-3")
    );
    // A write that lost its version says so on the page, without a press.
    h.break_history(Some("no room"));
    w.press("history-close");
    w.press("opt-store-1");
    w.settle();
    assert!(w.words("history-unsaved").contains("no room"));
}

#[test]
fn a_done_document_shows_its_versions_and_restores_none() {
    let (h, mut w) = with_versions();
    let mut doc = h.document();
    doc.meta.state = folio_core::DocState::Done;
    h.set_document(doc);
    w.settle();
    w.press("version-1");
    assert!(w.has("compare-text-version-goal"));
    assert!(w.words("version-cannot").contains(text_of("reverted_done")));
    assert!(!w.has("version-restore"));
}

#[test]
fn the_keyboard_opens_a_version() {
    let (h, mut w) = with_versions();
    w.rt.update(|_, tx| tx.focus("version-2", true));
    w.settle();
    w.key(rune::Key::Enter, rune::Mods::default());
    assert!(w.has("version-restore"));
    assert_eq!(h.previews().len(), 1);
}

#[test]
fn the_words_are_in_the_language_of_the_person() {
    for (lang, want) in [(Lang::Ru, "История"), (Lang::En, "History"), (Lang::Uk, "Історія")] {
        assert_eq!(texts::t(lang, "history"), want);
        assert_ne!(texts::t(lang, "cause_found"), "cause_found");
        assert_ne!(texts::t(lang, "why_thread"), "why_thread");
        assert_ne!(texts::t(lang, "why_thread"), texts::t(lang, "why_instruction"));
    }
}
