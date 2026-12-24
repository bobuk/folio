//! The window's host over a real file: the changes after a restart, and what reading them does.

use folio::window::FileHost;
use folio_ui::Host;

use super::*;

fn changes_of(h: &FileHost) -> Vec<BlockChange> {
    h.changes().expect("a file follows its changes").unwrap()
}

fn read(all: &[BlockChange]) -> Vec<(String, String)> {
    all.iter().map(|c| (c.block.clone(), c.version.clone())).collect()
}

#[test]
fn edits_made_while_the_window_was_closed_are_there_when_it_opens_and_opens_again() {
    let p = Plan::new(PLAN);
    p.revise("goal", "Keep all notes.");
    let first = changes_of(&FileHost::new(&p.file()));
    assert_eq!(first.len(), 1);
    // Opening it read nothing, and the next edit is compared with the same words.
    p.revise("goal", "Keep all notes in one place.");
    let again = changes_of(&FileHost::new(&p.file()));
    assert_eq!(again[0].before, first[0].before);
    assert_ne!(again[0].version, first[0].version);
    FileHost::new(&p.file()).read_changes(&read(&again)).unwrap();
    assert!(changes_of(&FileHost::new(&p.file())).is_empty());
    p.revise("goal", "Keep some notes in one place.");
    assert_eq!(p.only().0, "Keep all notes in one place.", "the words read last");
}

#[test]
fn a_late_acknowledgement_does_not_clear_a_newer_edit() {
    let p = Plan::new(PLAN);
    let h = FileHost::new(&p.file());
    p.revise("goal", "Keep all notes.");
    p.revise("later", "Think about sync.");
    let seen = read(&changes_of(&h));
    p.revise("goal", "Keep all notes here.");
    h.read_changes(&seen).unwrap();
    assert_eq!(p.only().0, "Keep every note in one place.");
    // Also when the newer edit has the very words that were seen, or only a new reason.
    p.revise("goal", "Keep all notes.");
    h.read_changes(&seen).unwrap();
    assert_eq!(p.changes().len(), 1);
    h.read_changes(&read(&changes_of(&h))).unwrap();
    assert!(p.changes().is_empty());
}

#[test]
fn a_version_goes_out_of_date_after_it_was_read_and_the_same_edit_came_again() {
    let p = Plan::new(PLAN);
    let h = FileHost::new(&p.file());
    p.revise("goal", "Keep all notes.");
    let seen = read(&changes_of(&h));
    p.revise("goal", "Keep every note in one place.");
    p.revise("goal", "Keep all notes.");
    h.read_changes(&seen).unwrap();
    assert_eq!(p.changes().len(), 1);
}

#[test]
fn an_edit_of_the_person_in_the_window_marks_nothing() {
    let p = Plan::new(PLAN);
    let h = FileHost::new(&p.file());
    let edit = Kind::Edit {
        block: "goal".into(),
        base: None,
        text: "Mine.".into(),
    };
    h.apply(Op::person(edit)).unwrap();
    assert!(changes_of(&h).is_empty());
}

#[test]
fn reading_leaves_the_file_and_the_work_as_they_were() {
    let p = Plan::new(PLAN);
    p.run(&["ask", "plan.md", "goal", "Why?"]);
    p.run(&["ask", "plan.md", "later", "--instruction", "Put search first."]);
    p.run(&["--as", "person", "pick", "plan.md", "store", "b"]);
    p.run(&["working", "plan.md", "--to", "t0001.1", "--note", "reads"]);
    p.revise("steps", "Write files.");
    let h = FileHost::new(&p.file());
    let state = || {
        let beside =
            [".base", ".events", ".status.json"].map(|s| std::fs::read(p.beside(&format!("plan{s}"))).unwrap());
        let result = p.run(&["result", "plan.md", "--json"]).out;
        let pending = p.run(&["pending", "plan.md", "--json"]).out;
        (p.text(), beside, result, pending, h.snapshot())
    };
    let before = state();
    let all = changes_of(&h);
    assert_eq!(state(), before, "looking");
    h.read_changes(&read(&all)).unwrap();
    assert!(changes_of(&h).is_empty());
    assert_eq!(state(), before, "reading");
}

#[test]
fn a_change_is_read_in_a_done_document_too() {
    let p = Plan::new(PLAN);
    p.revise("goal", "Keep all notes.");
    p.run(&["done", "plan.md"]);
    let h = FileHost::new(&p.file());
    let text = p.text();
    h.read_changes(&read(&changes_of(&h))).unwrap();
    assert!(changes_of(&h).is_empty());
    assert_eq!(p.text(), text);
}

#[test]
fn a_file_with_errors_keeps_its_changes_until_it_reads_again() {
    let p = Plan::new(PLAN);
    p.revise("goal", "Keep all notes.");
    let h = FileHost::new(&p.file());
    let seen = read(&changes_of(&h));
    p.by_hand("{#later}", "{#goal}");
    assert!(h.read_changes(&seen).is_err());
    p.by_hand("## Later {#goal}", "## Later {#later}");
    assert_eq!(p.changes().len(), 1);
}
