//! Putting back a saved version: a new edit of the person, with nothing of the document but the
//! words of that block.

use folio::host::{self, HostError, revert};
use folio_core::{
    Cause, CharRange, Content, Kind, MessageKind, Op, PartKind, PartRange, Passage, Revert, Stopped, SuggestionStatus,
    Writer,
};

use crate::common::notes::*;

const GOAL: &str = "Keep every note in one place.";

/// The decision with another question, options and reason, as an editor or an agent writes them.
const ASKED: &str =
    "Where do notes live?\n\n- [x] a) SQLite: one file {rec}\n- [ ] b) Files: one per note\n- own:\n\nCopying is easy.";
const ASKED_ANEW: &str =
    "Which store?\n\n- [ ] a) SQLite: one database {rec}\n- [ ] c) Cloud: a server\n- own:\n\nIt is fast.";

#[test]
fn a_restore_is_a_new_edit_of_the_person_that_names_its_version() {
    let n = notes();
    n.revise("goal", "One.", 10);
    n.revise("goal", "Two.", 20);
    let version = n.version("goal", "One.");
    let done = n.restore("goal", "One.", 30);
    assert_eq!(n.body("goal"), "One.");
    let told = n.told("goal");
    assert_eq!(told.len(), 4, "the versions before it stay");
    assert_eq!(told[3], (Writer::Person, Cause::Restored { version }, "One.".into()));
    let action = done.action.unwrap();
    assert_eq!((action.version, action.at), (Some(version), 30));
    // The first, the middle and the last one alike.
    n.restore("goal", GOAL, 40);
    assert_eq!(n.body("goal"), GOAL);
    n.restore("goal", "Two.", 50);
    assert_eq!(n.body("goal"), "Two.");
}

#[test]
fn a_preview_shows_both_sides_and_writes_nothing() {
    let n = notes();
    n.revise("goal", "One.", 10);
    let before = (n.text(), n.sidecars());
    let p = n.preview(&n.restoring("goal", GOAL)).unwrap();
    let turns: Vec<_> = p
        .blocks
        .iter()
        .map(|t| (t.block.as_str(), words(&t.now), words(&t.then)))
        .collect();
    assert_eq!(turns, [("goal", "One.".to_string(), GOAL.to_string())]);
    assert!(!p.asks());
    assert_eq!((n.text(), n.sidecars()), before);
    assert!(matches!(n.preview(&n.restoring("goal", "One.")), Err(Stopped::Refused(e)) if e.rule() == "restore.same"));
}

#[test]
fn the_heading_comes_back_and_the_place_the_id_and_the_attributes_stay() {
    let n = notes();
    let (before, order) = (n.doc(), |d: &folio_core::Document| {
        d.blocks
            .iter()
            .map(|b| (b.id.clone(), b.depends_on.clone(), b.attrs.clone()))
            .collect::<Vec<_>>()
    });
    n.apply(
        Op::agent(Kind::Revise {
            block: "steps".into(),
            base: before.block("steps").unwrap().content_version(),
            content: Content::Text { text: "One.".into() },
            depends_on: None,
            heading: Some("Work".into()),
        }),
        10,
    );
    let old = words(&Passage::of(before.block("steps").unwrap()));
    n.restore("steps", &old, 20);
    let after = n.doc();
    assert_eq!(after.block("steps").unwrap().heading.as_deref(), Some("Steps"));
    assert_eq!(order(&after), order(&before));
    let others = |d: &folio_core::Document| {
        let all = d.blocks.iter().filter(|b| b.id != "steps");
        all.map(|b| b.content.clone()).collect::<Vec<_>>()
    };
    assert_eq!(others(&after), others(&before));
}

#[test]
fn an_old_decision_comes_back_with_its_options_and_without_its_confirmation() {
    let n = notes();
    n.pick("store", 1, 10);
    assert!(n.confirmed("store"));
    n.by_hand(&ASKED.replace("[x] a", "[ ] a").replace("[ ] b", "[x] b"), ASKED_ANEW);
    n.pick("store", 1, 20);
    assert_eq!(n.body("store"), "Which store? [c]");
    assert!(n.confirmed("store"));
    let p = n.preview(&n.restoring("store", "Where do notes live? [b]")).unwrap();
    assert!(p.unconfirmed);
    n.restore("store", "Where do notes live? [b]", 30);
    let doc = n.doc();
    let d = doc.block("store").unwrap().content.decision().unwrap();
    let options: Vec<_> = d.options.iter().map(|o| (o.label.as_str(), o.text.as_str())).collect();
    assert_eq!(options, [("a", "SQLite: one file"), ("b", "Files: one per note")]);
    assert_eq!(
        (d.chosen, d.recommended, d.reason.as_str()),
        (Some(1), Some(0), "Copying is easy.")
    );
    assert!(!d.confirmed(), "an old confirmation came back");
    let waiting = host::load(&n.file()).unwrap().readiness;
    assert!(!waiting.ready(), "Done went through a decision nobody confirmed");
    n.pick("store", 1, 40);
    assert!(n.confirmed("store"));
}

#[test]
fn a_restored_answer_marks_what_follows_it_and_nothing_else() {
    let n = notes();
    n.pick("store", 1, 10);
    n.revise("steps", "Make a folder.", 20);
    n.revise("risks", "A lost folder.", 20);
    n.pick("sync", 1, 30);
    n.revise("steps", "Make a folder at once.", 40);
    assert!(n.marked().is_empty());
    let done = n.restore("store", "Where do notes live? [a]", 50);
    assert_eq!(n.marked(), ["steps", "risks"]);
    assert_eq!(done.events[0].rewrite, ["steps", "risks"]);
    assert!(n.confirmed("sync"), "another decision is not touched");
}

#[test]
fn a_text_from_before_a_choice_must_be_rewritten_for_every_choice_it_missed() {
    let n = notes();
    n.pick("store", 1, 10);
    n.revise("steps", "Files, at night.", 20);
    let store = n.log()[0].id;
    n.working("store", store, true, 21).unwrap();
    n.pick("sync", 1, 30);
    n.revise("steps", "Files, at once.", 40);
    let sync = n.log().last().unwrap().id;
    n.working("sync", sync, true, 41).unwrap();
    n.revise("risks", "A lost folder.", 42);
    assert!(n.marked().is_empty());

    // Written for these files and another sync.
    let p = n.preview(&n.restoring("steps", "Files, at night.")).unwrap();
    assert_eq!(p.rewrite, ["steps"]);
    n.restore("steps", "Files, at night.", 50);
    assert_eq!(n.marked(), ["steps"]);
    // The first one was written for neither choice; both ask for it.
    n.restore("steps", "Write the reader.\n\nThen the writer.\n\nThen the tests.", 60);
    assert_eq!(n.marked(), ["steps"]);
    let causes = host::status::read(&n.paths()).rewrites["steps"].clone();
    assert_eq!(causes.into_iter().collect::<Vec<_>>(), ["store", "sync"]);
    // The one for both choices of now has nothing to be rewritten for.
    n.restore("steps", "Files, at once.", 70);
    assert!(n.marked().is_empty());
}

#[test]
fn a_block_that_waits_for_something_else_is_no_result_of_a_restore() {
    let n = notes();
    n.revise("goal", "One.", 10);
    let back = n.restoring("goal", "Keep every note in one place.");
    let seen = n.preview(&back).unwrap();
    n.pick("sync", 1, 20);
    assert_eq!(n.marked(), ["steps"]);
    let p = n.preview(&back).unwrap();
    assert!(p.rewrite.is_empty() && p.settled.is_empty());
    assert!(seen.still(&p), "what the person saw is what happens");
    n.revert(&back, 30).unwrap();
    assert_eq!(n.marked(), ["steps"], "it waits as before");
}

#[test]
fn threads_stay_and_words_that_are_gone_or_there_twice_get_no_wider_place() {
    let n = notes();
    n.revise("goal", "Keep notes here.", 10);
    n.revise("goal", "Keep notes in a box, or in a box.", 20);
    let gone = n.ask("goal", Some("in a box, or"), 21);
    let whole = n.ask("goal", None, 22);
    let kept = n.ask("goal", Some("Keep notes"), 23);
    n.answer(&gone, "Since it is near.", 24);
    let before = n.doc().threads;
    let r = n.restoring("goal", "Keep notes here.");
    assert_eq!(n.preview(&r).unwrap().homeless, std::slice::from_ref(&gone));
    n.revert(&r, 30).unwrap();
    let doc = n.doc();
    let messages = |t: &[folio_core::Thread]| t.iter().map(|t| t.messages.clone()).collect::<Vec<_>>();
    assert_eq!(messages(&doc.threads), messages(&before));
    let anchor = |id| &doc.thread(id).unwrap().anchor;
    assert!(
        doc.find(anchor(&gone)).block().is_none(),
        "the place grew: {:?}",
        anchor(&gone)
    );
    assert!(!anchor(&gone).is_whole_block());
    assert!(anchor(&whole).is_whole_block());
    assert_eq!(anchor(&kept).quote, "Keep notes");
    assert!(doc.find(anchor(&kept)).block().is_some());
}

#[test]
fn a_thread_on_a_part_of_a_decision_waits_for_a_place_when_the_part_goes() {
    let n = notes();
    n.pick("store", 1, 5);
    n.by_hand(&ASKED.replace("[x] a", "[ ] a").replace("[ ] b", "[x] b"), ASKED_ANEW);
    n.pick("store", 1, 10);
    let doc = n.doc();
    let d = doc.block("store").unwrap().content.decision().unwrap();
    let range = CharRange { start: 9, end: 15 };
    let words = PartRange::of_option(d, PartKind::OptionText, 1, range).unwrap();
    n.person(
        Kind::AskPart {
            thread: None,
            block: "store".into(),
            words,
            text: "Whose server?".into(),
            kind: MessageKind::Question,
        },
        11,
    );
    let r = n.restoring("store", "Where do notes live? [b]");
    let t = n.doc().threads[0].clone();
    assert_eq!(t.anchor.part.as_ref().unwrap().kind, PartKind::OptionText);
    assert_eq!(n.preview(&r).unwrap().homeless, std::slice::from_ref(&t.id));
    n.revert(&r, 20).unwrap();
    let doc = n.doc();
    let now = &doc.threads[0];
    assert_eq!(now.messages, t.messages);
    assert!(!now.anchor.is_whole_block() && doc.find(&now.anchor).block().is_none());
}

#[test]
fn a_suggestion_for_the_words_that_went_is_out_of_date() {
    let n = notes();
    n.revise("goal", "One.", 10);
    let t = n.ask("goal", None, 11);
    let s = n.suggest(&t, "Better.", 12);
    n.restore("goal", GOAL, 20);
    assert_eq!(n.doc().suggestion(&s).unwrap().1.status, SuggestionStatus::Stale);
}

#[test]
fn a_block_that_changed_since_the_comparison_needs_a_new_one() {
    let n = notes();
    n.revise("goal", "One.", 10);
    let r = n.restoring("goal", GOAL);
    let seen = n.preview(&r).unwrap();
    n.by_hand("One.", "Meanwhile.");
    let before = n.text();
    let Err(Stopped::Moved(now)) = revert::revert(&n.file(), &r, &seen, 20) else {
        panic!("a restore went over words nobody compared");
    };
    assert_eq!(n.text(), before);
    assert_eq!(words(&now.blocks[0].now), "Meanwhile.");
    revert::revert(&n.file(), &r, &now, 21).unwrap();
    assert_eq!(n.body("goal"), GOAL);
    let told: Vec<_> = n.told("goal").into_iter().map(|(_, _, w)| w).collect();
    assert_eq!(
        told,
        [GOAL, "One.", "Meanwhile.", GOAL],
        "the words of the other writer are kept"
    );
}

#[test]
fn an_edit_of_another_block_goes_together_with_a_restore() {
    let n = notes();
    n.revise("goal", "One.", 10);
    let r = n.restoring("goal", GOAL);
    let seen = n.preview(&r).unwrap();
    n.by_hand("A full disk.", "A full disk by hand.");
    revert::revert(&n.file(), &r, &seen, 20).unwrap();
    assert_eq!(
        (n.body("goal").as_str(), n.body("risks").as_str()),
        (GOAL, "A full disk by hand.")
    );
}

#[test]
fn a_clash_with_the_file_keeps_both_sides() {
    let n = notes();
    n.revise("goal", "One.", 10);
    let Revert::Restore { version, .. } = n.restoring("goal", GOAL) else {
        unreachable!()
    };
    let doc = n.doc();
    let base = doc.block("goal").unwrap().content_version();
    let words = n.history("goal").versions.last().unwrap().words.clone().unwrap();
    n.by_hand("One.", "Meanwhile.");
    // Past the guard: the op was made on words the file does not have any more.
    let op = Op::person(Kind::Restore {
        block: "goal".into(),
        base,
        words,
        version,
        stale: vec![],
    });
    let events = n.log().len();
    let HostError::Clash { kept, .. } = host::apply(&n.file(), op, 20).unwrap_err() else {
        panic!("no clash");
    };
    assert_eq!(n.body("goal"), "Meanwhile.");
    assert!(std::fs::read_to_string(kept).unwrap().contains(GOAL));
    assert_eq!(n.log().len(), events, "nothing was restored, so there is no such event");
}

#[test]
fn a_done_document_and_a_version_that_went_are_refused() {
    let n = notes();
    n.revise("goal", "One.", 10);
    let r = n.restoring("goal", GOAL);
    let gone = Revert::Restore {
        block: "goal".into(),
        version: 99,
    };
    assert!(matches!(n.preview(&gone), Err(Stopped::Refused(e)) if e.rule() == "restore.gone"));
    for (block, at) in [("store", 11), ("sync", 12)] {
        n.pick(block, 0, at);
    }
    n.person(Kind::Done { at: 20 }, 20);
    let before = n.text();
    assert!(matches!(n.preview(&r), Err(Stopped::Refused(e)) if e.rule() == "done"));
    assert_eq!(n.text(), before);
    assert_eq!(n.history("goal").versions.len(), 2, "its versions can be read");
}
