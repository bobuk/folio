//! Who may open what (SPEC §10): an invitation opens its own document to one device, once, and a
//! right that is gone is gone at every call, on every way.

mod common;
#[path = "relay_access/invitations.rs"]
mod invitations;
mod relay_common;
#[path = "relay_access/rights.rs"]
mod rights;
#[path = "relay_access/sessions.rs"]
mod sessions;

#[test]
fn invitation_and_device_permissions_are_document_scoped() {
    relay_common::cases(&[
        ("a new home shares nothing", rights::a_new_home_shares_nothing),
        (
            "codes used in the other order open their own documents",
            sessions::codes_used_in_the_other_order,
        ),
        ("an invitation is good for one device", invitations::one_device),
        ("of many devices at once one is let in", invitations::one_of_many),
        (
            "one code sent to two devices lets one in",
            sessions::one_code_two_devices,
        ),
        ("an invitation ends after five minutes", invitations::five_minutes),
        ("a cancelled invitation opens nothing", invitations::cancelled),
        (
            "a pairing begun is over when its invitation goes",
            invitations::begun_and_gone,
        ),
        ("an offer without a document opens nothing", invitations::unbound),
        ("the code has folio's prefix", invitations::prefix),
        ("a stranger's id says nothing", rights::a_strangers_id_says_nothing),
        ("an answer names no file", rights::an_answer_names_no_file),
        (
            "a kept answer needs the right too",
            rights::a_kept_answer_needs_the_right,
        ),
        (
            "a revoked device leaves another one in",
            rights::a_revoked_device_leaves_another,
        ),
        (
            "a document switched off takes its rights along",
            rights::a_document_switched_off,
        ),
        (
            "a link in the document's place opens nothing",
            rights::a_link_in_its_place,
        ),
        ("the rights are in a private file", rights::the_rights_are_private),
        ("a damaged file lets nobody in", rights::a_damaged_file_lets_nobody_in),
        (
            "a live session ends with its right",
            sessions::a_live_session_ends_with_its_right,
        ),
        (
            "a right taken right after the pairing ends the session",
            sessions::a_right_taken_right_after_the_pairing,
        ),
        (
            "a device let in again and revoked at once is out",
            sessions::let_in_again_and_revoked_at_once,
        ),
        (
            "with nothing shared nobody comes in",
            sessions::with_nothing_shared_nobody_comes_in,
        ),
        (
            "a document of many devices ends all their sessions",
            sessions::a_document_of_many_devices,
        ),
        (
            "a waiting call ends with its document",
            sessions::a_waiting_call_ends_with_its_document,
        ),
        (
            "the common stream says nothing",
            sessions::the_common_stream_says_nothing,
        ),
        ("only the person shares", rights::only_the_person_shares),
    ]);
}
