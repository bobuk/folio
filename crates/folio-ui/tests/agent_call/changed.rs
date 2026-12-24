//! The conditions or the conversation changed after the person saw them: the window asks what is
//! true now, and starts nothing by itself.

use super::*;

#[test]
fn conditions_that_changed_meanwhile_are_shown_again() {
    let mut w = silent(Some(ready(true, true)), Lang::En);
    w.host.answer_calls(Err(CallError::Changed));
    // The window has not drawn the change yet.
    w.host.set_calling(Some(ready(true, true)));
    w.call();
    assert!(w.has("call-allow"), "it asks and does not start by itself");
    assert_eq!(w.host.calls().len(), 1);
}

#[rstest]
#[case::not_allowed(false, true, "call-allow")]
#[case::not_allowed_and_no_conversation(false, false, "call-allow")]
#[case::no_conversation(true, false, "call-new")]
#[case::ready(true, true, "call-allow")]
fn after_a_change_the_person_is_asked_what_the_new_offer_needs(
    #[case] agreed: bool,
    #[case] conversation: bool,
    #[case] button: &str,
) {
    let mut w = changes_to(Offer::Ready {
        terms: other_terms(),
        agreed,
        conversation,
    });
    for b in ["call-allow", "call-new"] {
        assert_eq!(w.has(b), b == button, "{b}");
    }
    assert!(w.words("call-folder").contains("/work/other"), "the new conditions");
    w.at(now() + 10);
    assert_eq!(w.host.calls().len(), 1, "nothing starts by itself");
}

/// A window whose call is answered with `Changed`, and the offer is `offer` from then on.
fn changes_to(offer: Offer) -> Win {
    let mut w = silent(Some(ready(true, false)), Lang::En);
    w.call();
    w.host.answer_calls(Err(CallError::Changed));
    w.host.set_calling(Some(offers(offer)));
    w.press("call-new");
    assert_eq!(w.host.calls().len(), 1);
    w
}

fn other_terms() -> Terms {
    Terms {
        directory: "/work/other".into(),
        mark: "m2".into(),
        ..terms()
    }
}

#[test]
fn a_conversation_bound_while_a_new_one_is_asked_about_goes_on_with_the_next_press() {
    let mut w = changes_to(Offer::Ready {
        terms: other_terms(),
        agreed: true,
        conversation: true,
    });
    assert!(w.host.calls()[0].new_conversation);
    w.host.answer_calls(Ok(()));
    w.press("call-allow");
    let calls = w.host.calls();
    assert_eq!(calls.len(), 2);
    assert!(!calls[1].new_conversation, "the bound conversation goes on");
    assert_eq!(calls[1].terms, other_terms());
    assert!(!w.has("call-panel"));
}

#[rstest]
#[case::nobody_bound(Offer::Unknown, "folio agent bind")]
#[case::unfit(Offer::Unfit(Unfit::Directory("/gone".into())), "/gone")]
fn an_agent_that_cannot_be_started_any_more_says_why_after_a_change(#[case] offer: Offer, #[case] want: &str) {
    let w = changes_to(offer);
    assert!(w.words("call-why").contains(want), "{}", w.words("call-why"));
    assert!(!w.has("call-allow") && !w.has("call-new"));
}
