//! What remains, on a folded thread and before Done; Done with it.

use rstest::rstest;

use super::*;

#[test]
fn a_folded_closed_thread_says_how_many_instructions_are_open() {
    let mut w = with(four_states());
    assert_eq!(w.says("open-t0001"), "открытых инструкций: 1");
    w.host
        .apply(report(mid(1, 3), 1, ReportOutcome::Completed, "Added trains."))
        .unwrap();
    w.settle();
    assert!(w.has("thread-t0001") && !w.has("open-t0001"));
}

#[rstest]
#[case::ru(Lang::Ru, "Открытых инструкций: ")]
#[case::en(Lang::En, "Open instructions: ")]
#[case::uk(Lang::Uk, "Відкритих інструкцій: ")]
fn the_exact_count_stands_before_done(#[case] lang: Lang, #[case] words: &str) {
    let mut w = with(plan());
    w.speak(lang);
    let says = |w: &Win, n: usize| assert_eq!(w.says("instructions-left"), format!("{words}{n}"));
    assert!(!w.has("instructions-left"), "nothing is left, and the strip says so");
    for (n, op) in [
        (1, ask("goal", "Add trains.", MessageKind::Instruction)),
        (2, instruct(1, "Add planes.")),
        (2, close(1)),
        (3, ask("steps", "Add an index.", MessageKind::Instruction)),
        (3, ask("steps", "Why?", MessageKind::Question)),
        (2, report(mid(1, 1), 1, ReportOutcome::Completed, "Added trains.")),
        (1, set_kind(mid(1, 2), MessageKind::Question)),
    ] {
        w.host.apply(op).unwrap();
        w.settle();
        says(&w, n);
    }
    let last = report(mid(2, 1), 1, ReportOutcome::Completed, "Added an index.");
    w.host.apply(last).unwrap();
    w.settle();
    assert!(!w.has("instructions-left") && w.has("done"));
}

#[rstest]
fn done_goes_through_with_open_instructions_and_asks_nothing(#[values(true, false)] button: bool) {
    let mut w = with(four_states());
    assert_eq!(w.says("instructions-left"), "Открытых инструкций: 1");
    assert!(!w.disabled("done"));
    if button {
        w.press("done");
    } else {
        w.cmd(Key::Command('d'));
    }
    let d = w.host.document();
    assert!(d.done() && !w.has("done-error"));
    assert_eq!(d.open_instructions().count(), 1, "Done closed the work");
    assert!(w.has("reopen") && !w.has("instructions-left"));
}

#[test]
fn after_done_the_states_and_reports_show_and_nothing_changes_them() {
    let mut w = with(four_states());
    w.cmd(Key::Command('d'));
    w.press("thread-t0001");
    assert_eq!(w.says("state-t0001.3"), "Инструкция · открыта");
    assert_eq!(w.says("report-t0001.4-1"), "Выполнено: Added planes.");
    assert!(!w.has("kind-t0001.3"));
    let threads = w.host.document().threads;
    w.press("msg-t0001.3");
    w.shortcut();
    assert_eq!(w.host.document().threads, threads);
}
