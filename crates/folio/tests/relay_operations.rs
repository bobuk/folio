#![cfg(feature = "window")]
//! An act on a device is the act of the window (SPEC §10): on two copies of one document the
//! person does the same in folio's window and on a phone, and both files, everything folio keeps
//! about them, and what the agent reads are the same.

mod common;
#[path = "relay_operations/ordinary.rs"]
mod ordinary;
#[path = "relay_operations/refused.rs"]
mod refused;
mod relay_common;
#[path = "relay_operations/twins.rs"]
mod twins;

#[test]
fn device_actions_match_file_host_results_and_events() {
    relay_common::cases(&[
        ("a question on a block", twins::a_question),
        ("an instruction on words of a block", twins::an_instruction_on_words),
        ("a question on a part of a decision", twins::a_question_on_a_part),
        ("a reply and another kind of a message", twins::a_reply_and_a_kind),
        (
            "comments on words of two blocks and of an answer",
            twins::comments_on_selected_words,
        ),
        ("a choice", twins::a_choice),
        ("the same choice again", twins::the_same_choice_again),
        ("the agent's choice confirmed", twins::a_choice_confirmed),
        ("an own answer", twins::an_own_answer),
        ("an edit", twins::an_edit),
        ("a suggestion accepted", twins::a_suggestion_accepted),
        ("a suggestion rejected", twins::a_suggestion_rejected),
        ("a thread closed and open again", twins::a_thread_closed_and_open),
        ("done and open again", twins::done_and_open_again),
        ("done while a decision holds", twins::done_too_early),
        ("a stale version", twins::a_stale_version),
        ("a stale suggestion", twins::a_stale_suggestion),
        ("an edit by hand of another block", twins::an_edit_elsewhere),
        ("an edit by hand of the same words", twins::an_edit_of_the_same_words),
        (
            "ordinary Markdown is asked about, never written",
            ordinary::asked_never_written,
        ),
        ("a list the person made a decision", ordinary::a_list_made_a_decision),
        (
            "an ordinary document with no title says no name of a file",
            ordinary::no_title,
        ),
        ("annotations that do not read", ordinary::annotations_that_do_not_read),
        ("no act of an agent has a way in", refused::no_act_of_an_agent),
        ("nobody chooses the author", refused::nobody_chooses_the_author),
        ("only the calls of the contract", refused::only_the_contract),
        ("a wait hears of the agent and of local edits", refused::a_wait_hears),
    ]);
}
