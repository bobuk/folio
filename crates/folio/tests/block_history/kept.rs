//! What the history file of a document keeps.

use folio::host::{self, HostError, history::MOST};
use folio_core::{Cause, Kind, NewBlock, Op, Reason, Writer};
use rstest::rstest;

use crate::common::folio;
use crate::common::notes::*;

const GOAL: &str = "Keep every note in one place.";

fn read(n: &Notes) -> String {
    std::fs::read_to_string(n.paths().history()).unwrap_or_default()
}

/// Entries of `block`, each about `size` bytes, as a folio before this one left them.
fn filled(block: &str, size: usize, times: u64) -> String {
    let mut out = String::from("{\"folio_history\":1}\n");
    for id in 1..=times {
        let text = format!("{id} {}", "x".repeat(size));
        let line = serde_json::json!({
            "id": id, "block": block, "at": id, "by": "person", "cause": if id == 1 { "first" } else { "edited" },
            "words": {"body": {"text": text}},
        });
        out.push_str(&line.to_string());
        out.push('\n');
    }
    out
}

fn put(n: &Notes, text: impl AsRef<[u8]>) {
    std::fs::create_dir_all(n.paths().dir).unwrap();
    std::fs::write(n.paths().history(), text).unwrap();
}

#[test]
fn the_words_before_the_first_change_come_first_then_every_written_version() {
    let n = notes();
    assert!(n.history("goal").versions.is_empty(), "nothing changed yet");
    n.edit("goal", "One.", 10);
    n.revise("goal", "Two.", 20);
    assert_eq!(
        n.told("goal"),
        [
            (Writer::Agent, Cause::First, GOAL.into()),
            (Writer::Person, Cause::Edited, "One.".into()),
            (Writer::Agent, Cause::Written, "Two.".into()),
        ]
    );
    let h = n.history("goal");
    assert_eq!(h.versions.iter().map(|v| v.at).collect::<Vec<_>>(), [20, 10, 10]);
    assert!(n.history("risks").versions.is_empty(), "another block has none of it");
    assert!(
        !n.text().contains("One.") && !n.text().contains("history"),
        "{}",
        n.text()
    );
}

#[test]
fn the_window_the_commands_and_the_agent_write_the_same_history_with_their_causes() {
    let n = notes();
    let run = |args: &[&str]| {
        let r = folio(n.dir(), args, None);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{args:?}");
    };
    run(&["--as", "person", "pick", "plan.md", "store", "b"]);
    let v = n.doc().block("steps").unwrap().content_version().to_string();
    let why = [
        "--reason-decision",
        "store",
        "--reason-choice",
        "b",
        "--reason",
        "Fits files",
    ];
    run(&[
        &["revise", "plan.md", "steps", "--base", &v, "Make a folder."][..],
        &why,
    ]
    .concat());
    n.edit("risks", "A lost folder.", 20);
    let thread = n.ask("goal", Some("one place"), 30);
    let s = n.suggest(&thread, "one folder", 31);
    n.accept(&s, 32);

    assert_eq!(n.told("store")[1].1, Cause::Picked);
    assert_eq!(
        n.told("risks")[1],
        (Writer::Person, Cause::Edited, "A lost folder.".into())
    );
    let accepted = Cause::Accepted { thread, suggestion: s };
    let words = "Keep every note in one folder.";
    assert_eq!(n.told("goal")[1], (Writer::Person, accepted, words.into()));
    let steps = n.history("steps");
    let [Reason::Decision { block, .. }, Reason::Text(text)] = &steps.versions[0].reasons[..] else {
        panic!("{steps:?}");
    };
    assert_eq!((block.as_str(), text.as_str()), ("store", "Fits files"));
}

#[test]
fn an_added_block_starts_with_its_own_words() {
    let n = notes();
    let block = NewBlock {
        id: "more".into(),
        section: None,
        heading: Some("More".into()),
        attrs: Default::default(),
        depends_on: vec![],
        content: folio_core::Content::Text { text: "Later.".into() },
    };
    n.apply(Op::agent(Kind::Add { after: None, block }), 10);
    assert_eq!(n.told("more"), [(Writer::Agent, Cause::Written, "Later.".into())]);
}

#[test]
fn an_edit_past_folio_is_found_once_with_the_time_it_was_found() {
    let n = notes();
    n.edit("risks", "A lost folder.", 10);
    n.by_hand(GOAL, "By hand.");
    n.by_hand("A lost folder.", "Lost by hand.");
    let at = |t| {
        n.history_at("goal", t)
            .versions
            .iter()
            .map(|v| (v.by, v.cause.clone(), v.at))
            .collect::<Vec<_>>()
    };
    let found = [(Writer::Unknown, Cause::Found, 50), (Writer::Agent, Cause::First, 50)];
    assert_eq!(at(50), found);
    let text = read(&n);
    // The agent's reader, a look at another block and a new window find nothing more.
    host::reconcile(&n.file(), 60).unwrap();
    assert_eq!(at(70), found);
    assert_eq!(
        n.told("risks")[2],
        (Writer::Unknown, Cause::Found, "Lost by hand.".into())
    );
    assert_eq!(read(&n), text);
}

#[test]
fn an_op_after_an_edit_past_folio_keeps_both_versions_apart() {
    let n = notes();
    n.edit("risks", "A lost folder.", 10);
    n.by_hand(GOAL, "By hand.");
    n.edit("goal", "By me.", 20);
    let told = n.told("goal");
    let want = [
        (Cause::First, GOAL),
        (Cause::Found, "By hand."),
        (Cause::Edited, "By me."),
    ];
    let told: Vec<_> = told.iter().map(|(_, c, w)| (c.clone(), w.as_str())).collect();
    assert_eq!(told, want);
}

#[test]
fn a_refused_repeated_or_unwritten_change_makes_no_version() {
    let n = notes();
    n.edit("goal", "One.", 10);
    let kept = read(&n);
    let stale = n.revision("goal", "Two.");
    n.edit("goal", "One.", 11);
    n.pick("store", 0, 12);
    assert_eq!(
        read(&n),
        kept,
        "the same words, or the same option confirmed, are no version"
    );
    n.edit("goal", "Three.", 13);
    let kept = read(&n);
    assert!(host::apply(&n.file(), stale, 14).is_err());
    let own = Kind::Own {
        block: "goal".into(),
        text: "no".into(),
        base: None,
    };
    assert!(host::apply(&n.file(), Op::person(own), 14).is_err());
    n.ask("goal", None, 15);
    assert_eq!(read(&n), kept);
}

#[test]
fn a_clash_keeps_the_versions_that_are_in_the_file() {
    let n = notes();
    n.edit("risks", "A lost folder.", 10);
    let doc = n.doc();
    let base = doc.block("goal").unwrap().content_version();
    n.by_hand(GOAL, "By hand.");
    let op = Op::agent(Kind::Revise {
        block: "goal".into(),
        base,
        content: folio_core::Content::Text { text: "Clash.".into() },
        depends_on: None,
        heading: None,
    });
    let e = host::apply(&n.file(), op, 20).unwrap_err();
    let HostError::Clash { kept, .. } = e else {
        panic!("{e}")
    };
    assert!(std::fs::read_to_string(kept).unwrap().contains("Clash."));
    let told: Vec<_> = n.told("goal").into_iter().map(|(_, c, _)| c).collect();
    assert_eq!(told, [Cause::First, Cause::Found]);
    assert!(!read(&n).contains("Clash."));
}

#[test]
fn a_document_written_anew_keeps_the_versions_of_the_blocks_it_has() {
    let n = notes();
    n.edit("goal", "One.", 10);
    host::replace_at(&n.file(), &n.text().replace("One.", "Anew."), 20).unwrap();
    assert_eq!(n.told("goal")[2], (Writer::Unknown, Cause::Replaced, "Anew.".into()));
    let kept = read(&n);
    // `folio fmt` changes no words.
    host::replace_at(&n.file(), &n.text().replace("A full disk.\n", "A full disk.\n\n"), 30).unwrap();
    assert_eq!(read(&n), kept);
}

#[test]
fn the_oldest_whole_versions_go_when_the_file_is_full_and_the_rest_still_read() {
    let n = notes();
    put(&n, filled("goal", MOST / 4, 3));
    n.edit("goal", &format!("4 {}", "y".repeat(MOST / 4)), 10);
    let size = std::fs::metadata(n.paths().history()).unwrap().len() as usize;
    assert!(size <= MOST, "{size}");
    assert!(size > MOST / 2, "more went than had to: {size}");
    let h = n.history("goal");
    assert_eq!((h.dropped, h.damaged, h.unsaved.clone()), (true, 0, None));
    let last = h.versions[0].id;
    // What the file had in front of the edit was not what the log ended with.
    let ids: Vec<u64> = h.versions.iter().map(|v| v.id).collect();
    assert!(ids.windows(2).all(|w| w[0] == w[1] + 1), "{ids:?}");
    let oldest = h.versions.last().unwrap();
    assert!(oldest.id > 1 && last > oldest.id);
    let said = words(oldest.words.as_ref().unwrap());
    n.restore("goal", &said, 20);
    assert_eq!(n.body("goal"), said);
}

#[test]
fn a_version_too_long_to_keep_has_its_place_and_no_words() {
    let n = notes();
    n.edit("goal", "One.", 10);
    n.edit("goal", &"z".repeat(MOST), 20);
    let h = n.history("goal");
    assert_eq!(h.versions.len(), 3);
    assert_eq!((h.versions[0].at, &h.versions[0].words), (20, &None));
    assert!(!h.dropped, "the shorter ones stay");
    assert_eq!(n.history("goal"), h, "looking again adds nothing");
    let r = folio_core::Revert::Restore {
        block: "goal".into(),
        version: h.versions[0].id,
    };
    assert!(n.preview(&r).is_err());
    n.restore("goal", "One.", 30);
    assert_eq!(n.body("goal"), "One.");
    assert!(std::fs::metadata(n.paths().history()).unwrap().len() < 10_000);
}

#[test]
fn a_damaged_line_is_told_and_takes_no_other_with_it() {
    let n = notes();
    n.edit("goal", "One.", 10);
    let mut raw = std::fs::read(n.paths().history()).unwrap();
    // A write cut in the middle, with bytes that are no text.
    raw.extend_from_slice(b"{\"id\":3,\"block\":\"goal\",\"wor\xff\xfe");
    put(&n, &raw);
    n.edit("goal", "Two.", 20);
    let h = n.history("goal");
    assert_eq!((h.damaged, h.versions.len()), (1, 3));
    assert_eq!(h.versions[0].id, 4, "the number of the lost one is not given again");
    n.restore("goal", GOAL, 30);
    assert_eq!(n.body("goal"), GOAL);
    let kept = std::fs::read(n.paths().history()).unwrap();
    assert!(
        kept.windows(2).any(|w| w == b"\xff\xfe"),
        "folio threw away what it cannot read"
    );
}

/// The file is there and folio cannot take it for its own.
fn foreign(n: &Notes, how: &str) {
    std::fs::create_dir_all(n.paths().dir).unwrap();
    match how {
        "a newer folio" => put(n, "{\"folio_history\":2}\n{\"new\":1}\n"),
        "no history" => put(n, "something else\n"),
        _ => std::fs::create_dir(n.paths().history()).unwrap(),
    }
}

#[rstest]
#[case("a newer folio")]
#[case("no history")]
#[case("not readable")]
fn a_history_that_cannot_be_used_stays_and_the_document_is_written_with_a_warning(#[case] how: &str) {
    let n = notes();
    foreign(&n, how);
    let before = n.paths().history().is_file().then(|| read(&n));
    let done = n.edit("goal", "One.", 10);
    assert!(done.unsaved.is_some());
    assert_eq!(n.body("goal"), "One.");
    let h = n.history("goal");
    assert!(h.versions.is_empty() && h.unsaved.is_some(), "{h:?}");
    let r = folio(n.dir(), &["--as", "person", "pick", "plan.md", "store", "b"], None);
    assert_eq!(r.code, 0);
    assert!(r.err.contains("history"), "{}", r.err);
    assert_eq!(n.paths().history().is_file().then(|| read(&n)), before);
    // The way back works from what the action itself keeps.
    let a = n.edit("goal", "Three.", 30).action.unwrap();
    n.undo(a, 31).unwrap();
    assert_eq!(n.body("goal"), "One.");
}

#[test]
fn a_version_that_could_not_be_saved_is_told_apart_from_an_edit_past_folio() {
    let n = notes();
    n.edit("goal", "One.", 10);
    let kept = std::fs::read(n.paths().history()).unwrap();
    std::fs::remove_file(n.paths().history()).unwrap();
    std::fs::create_dir(n.paths().history()).unwrap();
    assert!(n.edit("goal", "Two.", 20).unsaved.is_some());
    std::fs::remove_dir(n.paths().history()).unwrap();
    put(&n, kept);
    assert_eq!(n.told("goal")[2], (Writer::Person, Cause::Late, "Two.".into()));
}

#[rstest]
#[case::the_first_words(false, &["By hand."])]
#[case::words_of_folio(true, &["By hand."])]
#[case::after_two_edits(true, &["By hand.", "By hand again."])]
#[case::the_first_words_after_two_edits(false, &["By hand.", "By hand again."])]
fn old_words_put_back_past_folio_are_an_edit_past_folio(#[case] edited: bool, #[case] found: &[&str]) {
    let n = notes();
    // folio wrote the file, so there is a base also where this block has no version yet.
    n.edit("risks", "A lost folder.", 10);
    if edited {
        n.revise("goal", "One.", 11);
    }
    let old = n.body("goal");
    let mut now = old.clone();
    for words in found {
        n.by_hand(&now, words);
        now = words.to_string();
        assert_eq!(n.told("goal").last().unwrap().2, now);
    }
    n.by_hand(&now, &old);
    let told = n.told("goal");
    assert_eq!(told.last(), Some(&(Writer::Unknown, Cause::Found, old)));
    assert!(told.iter().all(|(_, c, _)| *c != Cause::Late), "{told:?}");
    assert_eq!(n.told("goal"), told, "looking again adds nothing");
}

#[test]
fn a_version_lost_after_an_edit_past_folio_is_still_a_late_one() {
    let n = notes();
    n.edit("goal", "One.", 10);
    n.by_hand("One.", "By hand.");
    assert_eq!(n.told("goal").len(), 3);
    let kept = std::fs::read(n.paths().history()).unwrap();
    std::fs::remove_file(n.paths().history()).unwrap();
    std::fs::create_dir(n.paths().history()).unwrap();
    assert!(n.edit("goal", "Two.", 20).unsaved.is_some());
    std::fs::remove_dir(n.paths().history()).unwrap();
    put(&n, kept);
    assert_eq!(n.told("goal")[3], (Writer::Person, Cause::Late, "Two.".into()));
}

#[test]
fn a_lost_history_starts_again_with_the_next_change() {
    let n = notes();
    n.edit("goal", "One.", 10);
    std::fs::remove_file(n.paths().history()).unwrap();
    assert!(n.history("goal").versions.is_empty());
    n.edit("goal", "Two.", 20);
    let told: Vec<_> = n.told("goal").into_iter().map(|(_, c, w)| (c, w)).collect();
    assert_eq!(told, [(Cause::First, "One.".into()), (Cause::Edited, "Two.".into())]);
}

#[test]
fn reading_a_change_takes_no_version_and_a_version_marks_nothing_read() {
    use folio::host::changes;
    let n = notes();
    n.revise("goal", "One.", 10);
    let unread = changes::list(&n.file()).unwrap();
    let before = n.sidecars();
    let h = n.history("goal");
    n.preview(&n.restoring("goal", GOAL)).unwrap();
    assert_eq!(n.sidecars(), before, "a look at the versions wrote something");
    assert_eq!(changes::list(&n.file()).unwrap(), unread);
    changes::acknowledge(&n.file(), &[("goal".into(), unread[0].version.clone())]).unwrap();
    assert!(changes::list(&n.file()).unwrap().is_empty());
    assert_eq!(n.history("goal"), h);
}

#[test]
fn an_old_file_keeps_what_folio_does_not_know_through_a_restore() {
    let n = notes();
    n.edit("goal", "One.", 10);
    n.restore("goal", GOAL, 20);
    assert_eq!(
        n.text().replace(" author=person", ""),
        NOTES,
        "only who wrote the block last is new"
    );
}

#[test]
fn the_logs_have_no_limit_of_the_history() {
    let n = notes();
    n.edit("goal", "One.", 10);
    let log = n.paths().events();
    let mut text = std::fs::read_to_string(&log).unwrap();
    text.push_str(&format!("{{\"note\":\"{}\"}}\n", "e".repeat(MOST)));
    std::fs::write(&log, &text).unwrap();
    n.edit("goal", "Two.", 20);
    let now = std::fs::read_to_string(&log).unwrap();
    assert!(now.starts_with(&text) && now.len() > text.len());
}
