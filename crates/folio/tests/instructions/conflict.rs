//! Two writers of one state (SPEC §4): the file's version stays, folio's goes to the conflict
//! file, and an old copy saved over a report does not lose it in silence.

use super::*;

impl Doc {
    fn conflicts(&self) -> Vec<String> {
        let mut all: Vec<PathBuf> = std::fs::read_dir(self.path(".folio"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.to_string_lossy().contains(".conflict-"))
            .collect();
        all.sort();
        all.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect()
    }
}

#[test]
fn a_report_against_a_withdrawal_by_hand_keeps_both() {
    let d = doc();
    d.instruct("Add trains.");
    let open = "kind=instruction state.1=open";
    let withdrawn = "kind=question state.1=withdrawn";
    let by_hand = d.text().replace(open, withdrawn);
    assert!(by_hand.contains(withdrawn));
    d.save(&by_hand);
    let r = d.report("t0001.1", 1, "Added trains.");
    assert_eq!(r.code, 5, "{}", r.err);
    assert!(
        r.err.contains("message t0001.1") && r.err.contains(".conflict-"),
        "{}",
        r.err
    );
    assert_eq!(d.text(), by_hand);
    let kept = d.conflicts();
    assert_eq!(kept.len(), 1);
    assert!(
        kept[0].contains("state.1=completed report.1=\"Added trains.\""),
        "{}",
        kept[0]
    );
    assert_eq!(d.result()["instructions"][0]["state"], "withdrawn");
}

#[test]
fn a_withdrawal_against_a_report_by_hand_keeps_both() {
    let d = doc();
    d.instruct("Add trains.");
    d.save(&d.text().replace("state.1=open", "state.1=completed report.1=Added."));
    let by_hand = d.text();
    assert_eq!(d.run("kind", &["t0001.1", "question"]).code, 5);
    assert_eq!(d.text(), by_hand);
    assert!(d.conflicts()[0].contains("kind=question state.1=withdrawn"));
}

#[test]
fn an_old_copy_saved_over_a_report_keeps_the_report_in_the_conflict_file() {
    let d = doc();
    d.instruct("Add trains.");
    let old = d.text();
    d.report("t0001.1", 1, "Added trains.");
    d.save(&old);
    let r = d.run("ask", &["steps", "Why a table?"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.contains("the state of message t0001.1"), "{}", r.err);
    assert!(d.conflicts()[0].contains("report.1=\"Added trains.\""));
    assert_eq!(d.pending()[0]["state"], "open", "the work is not lost either");
}

#[test]
fn a_report_and_an_edit_of_something_else_by_hand_both_stay() {
    let d = doc();
    d.instruct("Add trains.");
    d.save(&d.text().replace("1. Make a table.", "1. Make a table, by hand."));
    assert_eq!(d.report("t0001.1", 1, "Added trains.").code, 0);
    assert!(d.text().contains("by hand.") && d.text().contains("state.1=completed"));
    assert!(d.conflicts().is_empty());
}
