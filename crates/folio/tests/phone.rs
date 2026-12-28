#![cfg(all(unix, feature = "window"))]
//! The page of a shared document (docs/phone.md) in real browsers: Chromium and WebKit open the
//! built page from the real service and use its controls, and the real folio answers.
//!
//! It needs `cargo`, `node`, `npm` and both browsers (`npm run browsers` in `web/` gets them), and
//! fails when one is not there.

#[path = "phone/access.rs"]
mod access;
#[path = "phone/actions.rs"]
mod actions;
#[path = "phone/after_done.rs"]
mod after_done;
#[path = "phone/browser.rs"]
mod browser;
mod common;
#[allow(dead_code)]
#[path = "relay_lifecycle/computer.rs"]
mod computer;
#[path = "phone/conflicts.rs"]
mod conflicts;
#[path = "phone/drive.rs"]
mod drive;
#[allow(dead_code)]
#[path = "../examples/folio_phone.rs"]
mod example;
#[path = "phone/finish.rs"]
mod finish;
#[path = "phone/layout.rs"]
mod layout;
#[path = "phone/legacy.rs"]
mod legacy;
#[path = "phone/offline.rs"]
mod offline;
#[path = "phone/private.rs"]
mod private;
mod relay_common;
#[allow(dead_code)]
#[path = "relay_transport/service.rs"]
mod service;
#[path = "phone/site.rs"]
mod site;
#[allow(dead_code)]
#[path = "relay_operations/twins.rs"]
mod twins;
#[allow(dead_code)]
#[path = "relay_transport/wire.rs"]
mod wire;
#[allow(dead_code)]
#[path = "phone/world.rs"]
mod world;

#[test]
fn browser_actions_match_window_state_anchors_events_and_outcome() {
    relay_common::cases(&[
        (
            "every act on the page is the act of the window",
            actions::the_same_as_in_the_window,
        ),
        (
            "an open field shows the kind it sends",
            actions::an_open_field_shows_the_kind_it_sends,
        ),
    ]);
}

#[test]
fn browser_layout_selection_and_updates_preserve_reading_and_input() {
    relay_common::cases(&[
        (
            "both themes, every part, no overflow, large controls",
            layout::everything_is_shown,
        ),
        (
            "the next decision goes around and chooses nothing",
            layout::next_goes_around_and_chooses_nothing,
        ),
        (
            "an update moves nothing and takes no words",
            layout::an_update_moves_nothing_and_takes_no_words,
        ),
        (
            "a selection is seen and lives on",
            layout::a_selection_is_seen_and_lives_on,
        ),
        ("any words can be commented", layout::any_words_can_be_commented),
        ("the language stays on the page", layout::the_language_stays_on_the_page),
    ]);
}

#[test]
fn offline_reopening_and_lost_acknowledgements_preserve_order_without_duplicates() {
    relay_common::cases(&[
        (
            "a reload with no connection has everything",
            offline::reopened_with_no_connection,
        ),
        ("an answer that was lost is asked for", offline::an_answer_that_was_lost),
        (
            "a connection that goes before the act leaves",
            offline::a_connection_that_goes_before_it_leaves,
        ),
        (
            "a connection that goes while the person types",
            offline::a_connection_that_goes_while_the_person_types,
        ),
        (
            "a connection that goes with no word is noticed",
            offline::a_connection_that_goes_with_no_word,
        ),
        ("two tabs are one queue", offline::two_tabs),
        (
            "a browser that keeps nothing says so",
            offline::a_browser_that_keeps_nothing,
        ),
        (
            "a computer that is away took no right",
            offline::a_computer_that_is_away,
        ),
    ]);
}

#[test]
fn changed_choices_and_uncertain_quotes_require_explicit_resolution_before_done() {
    relay_common::cases(&[
        (
            "a choice on a changed decision waits",
            conflicts::a_choice_on_a_changed_decision,
        ),
        (
            "an own answer on a changed decision waits",
            conflicts::an_own_answer_on_a_changed_decision,
        ),
        (
            "an answer that is written while the decision changes",
            conflicts::an_answer_that_is_written_while_the_decision_changes,
        ),
        (
            "words that are not certain wait for others",
            conflicts::words_that_are_not_certain_any_more,
        ),
        ("words that moved are found", conflicts::words_that_moved),
        (
            "Done waits for what came before it",
            conflicts::done_waits_for_what_came_before,
        ),
        (
            "Done does not pass a conflict",
            conflicts::done_does_not_pass_a_conflict,
        ),
        (
            "Done does not finish a decision nobody saw",
            conflicts::done_does_not_finish_a_decision_nobody_saw,
        ),
        ("Done again is the same Done", conflicts::done_again_is_the_same_done),
        (
            "what is done after Done takes it back",
            after_done::a_change_takes_it_back,
        ),
        (
            "a Done that did not arrive is not sent after a change",
            after_done::one_that_did_not_arrive,
        ),
        (
            "a Done that arrived stays, and the later choice is told",
            after_done::one_that_arrived,
        ),
        (
            "nothing waits behind a Done that is held",
            after_done::nothing_waits_behind_a_held_one,
        ),
        ("a late Done finishes no newer choice", finish::a_late_done),
        (
            "folio checks the decisions that were seen",
            finish::only_the_decisions_that_were_seen,
        ),
        (
            "Done with no decisions is as before",
            finish::done_with_no_decisions_is_as_before,
        ),
        (
            "an edit at the last moment keeps it open",
            finish::an_edit_at_the_last_moment,
        ),
        (
            "an edit of a text is merged",
            finish::an_edit_of_a_text_does_not_stop_it,
        ),
    ]);
}

#[test]
fn access_is_checked_before_replay_and_revocation_clears_local_work() {
    relay_common::cases(&[
        (
            "a photo of the window's code opens one document",
            access::a_code_of_the_window,
        ),
        (
            "a code opens its document over a slow connection too",
            access::a_code_with_a_slow_connection,
        ),
        ("one browser is out, the other stays", access::one_browser_out),
        ("a browser is out while it reads", access::a_browser_out_while_it_reads),
        (
            "a document that is off is erased, the other stays",
            access::a_document_that_is_off,
        ),
        ("the last document is off", access::the_last_document_is_off),
        ("two computers do not know each other's browser", access::two_computers),
        ("another address takes the browser with it", access::another_address),
    ]);
}

#[test]
fn served_page_uses_pinned_client_and_keeps_document_data_private() {
    relay_common::cases(&[
        (
            "a document does nothing in the browser",
            private::a_document_does_nothing,
        ),
        ("the service sees nothing of it", private::the_service_sees_nothing),
        ("the client is the pinned one", private::the_client_is_the_pinned_one),
        ("the page's own rules and types", private::the_rules_of_the_page),
    ]);
}

#[test]
fn browser_actions_preserve_legacy_files_and_ordinary_markdown() {
    relay_common::cases(&[
        ("an old file keeps every line", legacy::an_old_file),
        ("ordinary Markdown keeps every byte", legacy::ordinary_markdown),
    ]);
}
