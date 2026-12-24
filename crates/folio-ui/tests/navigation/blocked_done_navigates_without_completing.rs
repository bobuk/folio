//! What holds Done, and that nothing finishes while it does.

use folio_core::{Document, Kind, Policy};
use folio_ui::sample;
use rstest::rstest;
use rune::{Key, Mods};

use crate::common::*;

/// Every kind of what holds Done, and where it leads.
#[rstest]
#[case::standalone(Policy::standalone())]
#[case::cm(Policy::cm())]
fn a_blocked_done_leads_to_what_holds_it_and_finishes_after(#[case] policy: Policy) {
    let mut doc = sample::document();
    doc.blocks[2].rewrite = true;
    let r = doc.readiness(&policy);
    let mut want: Vec<String> = vec!["decision-r1".into(), "block-store".into()];
    want.extend(r.open_threads.iter().map(|t| format!("thread-{t}")));
    // Open threads hold Done in CM only.
    assert_eq!(want.len() > 2, policy.open_threads_hold);
    let mut w = navigated(doc, policy, NARROW);
    assert!(w.words("done").contains(text_of("done_held")));
    for go in [|w: &mut Win| w.press("done"), |w: &mut Win| w.cmd(Key::Command('d'))] {
        w.wheel(20_000.0);
        go(&mut w);
        assert_eq!(w.focus().as_deref(), Some("decision-r1"));
        assert!(w.on_page("block-r1"));
    }
    for (i, key) in want.iter().enumerate() {
        w.press(&format!("hold-{i}"));
        assert_eq!(w.focus().as_ref(), Some(key));
        assert!(w.on_page(if i == 0 { "block-r1" } else { key }), "{key}");
    }
    assert!(!w.has(&format!("hold-{}", want.len())));
    assert!(w.host.applied().is_empty() && !w.host.document().done());
    // Everything is answered: Done is Done again.
    let mut doc = w.host.document();
    doc.blocks[2].rewrite = false;
    doc.threads.clear();
    w.host.set_document(doc);
    person(
        &w,
        Kind::Pick {
            block: "r1".into(),
            option: 0,
            base: None,
        },
    );
    w.settle();
    assert!(w.words("done").contains(text_of("done")));
    w.press("done");
    assert!(w.host.document().done());
}

#[test]
fn done_of_an_empty_document_says_that_it_is_empty() {
    let mut w = navigated(Document::default(), Policy::standalone(), NARROW);
    w.cmd(Key::Command('d'));
    assert_eq!(w.words("notice-words"), text_of("empty_document"));
    inside(&w, "notice", NARROW);
    w.key(Key::Escape, Mods::default());
    w.press("hold-0");
    assert!(w.has("notice") && w.host.applied().is_empty());
}
