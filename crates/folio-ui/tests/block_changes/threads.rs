//! The changes of the agent on a page whose threads stand beside their words: one that both the
//! marks and the cards are drawn on.

use folio_core::ThreadId;
use rstest::rstest;

use super::common::beside::{LANE, TIGHT, ask, host, texts};
use super::*;

const FIRST: &str = "The daemon reads every note at the start.\n\nThen it builds an index of the words.\n\n";

/// The person asked about `asked` in `was`; then the agent made `now` of it.
fn window(was: &Document, asked: (&str, &str), now: &Document, size: (f32, f32)) -> (Win, ThreadId) {
    let host = host(was.clone()).with_navigation();
    let t = ask(&host, asked.0, Some(asked.1));
    let threads = host.document().threads;
    let now = Document { threads, ..now.clone() };
    host.set_changes(now.clone(), changes(was, &now, "v1"));
    let mut w = open(host, None, size);
    w.rt.window_focus(true);
    pass(&mut w, 0.3);
    (w, t)
}

/// In a wide page the card is at the line of its quote; in a narrow one it is under it, and over
/// what stands `below`.
fn beside_words(w: &Win, t: &ThreadId, below: Option<&str>, wide: bool) {
    let (card, line) = (w.card(t), w.rect(&format!("quote-{t}")));
    if wide {
        assert!((card[1] - line[1]).abs() < 6.0, "{card:?} is not at {line:?}");
        return;
    }
    assert!(card[1] >= line[1] + line[3], "{card:?} is not under {line:?}");
    if let Some(below) = below {
        assert!(card[1] + card[3] <= w.line(below)[1], "{card:?} is over «{below}»");
    }
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn a_change_behind_a_card_is_seen_and_read_where_its_words_are(#[case] size: (f32, f32)) {
    let of = |end: &str| texts(&[("plan", &format!("{FIRST}A start {end}."))]);
    let (mut w, t) = window(&of("is slow"), ("plan", "every note"), &of("is fast"), size);
    beside_words(&w, &t, Some("Then it builds"), size == LANE);
    let (mark, line) = (w.rect("changed-1-plan"), w.line("A start is fast"));
    assert!(mark[1] >= line[1] - 1.0 && mark[1] + mark[3] <= line[1] + line[3] + 1.0);
    assert!(w.has("mark-plan") && w.has(&format!("quote-{t}")));
    tap(&mut w, "head");
    pass(&mut w, 1.3);
    assert_eq!(unread(&w), [""; 0]);
}

#[test]
fn a_changed_word_in_a_quote_keeps_the_quote_and_the_mark() {
    let of = |what: &str| texts(&[("plan", &format!("{FIRST}The index lives in {what} memory only."))]);
    let (w, t) = window(&of("slow"), ("plan", "index lives in slow memory"), &of("fast"), LANE);
    let (quote, mark) = (w.rect(&format!("quote-{t}")), w.rect("changed-1-plan"));
    assert!(!w.has(&format!("uncertain-{t}")));
    assert!(quote[0] < mark[0] && mark[0] + mark[2] < quote[0] + quote[2]);
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn a_card_goes_down_with_its_words_when_a_comparison_opens_over_them(#[case] size: (f32, f32)) {
    let of = |first: &str| texts(&[("plan", first), ("after", "Backups are made at night.")]);
    let (mut w, t) = window(&of("Old plan."), ("after", "Backups"), &of("New plan."), size);
    let was = w.card(&t)[1];
    tap(&mut w, "mark-plan");
    pass(&mut w, 0.3);
    assert!(w.has("compare-plan") && w.card(&t)[1] > was);
    beside_words(&w, &t, None, size == LANE);
}

#[rstest]
#[case::wide(LANE)]
#[case::narrow(TIGHT)]
fn a_thread_leaves_a_removed_block_with_its_words(#[case] size: (f32, f32)) {
    let words = "The daemon reads every note at the start of the day.";
    let was = texts(&[("plan", words), ("after", "Backups are made at night.")]);
    let now = texts(&[("after", &format!("Backups are made at night.\n\n{words}"))]);
    let (w, t) = window(&was, ("plan", "reads every note"), &now, size);
    assert!(w.has("gone-plan") && !w.has(&format!("uncertain-{t}")));
    let gone = w.rect("gone-plan");
    assert!(gone[1] + gone[3] <= w.rect("block-after")[1]);
    beside_words(&w, &t, None, size == LANE);
}
