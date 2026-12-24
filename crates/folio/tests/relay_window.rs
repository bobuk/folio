#![cfg(feature = "window")]
//! The window's sharing controls (SPEC §10) over the files the command line uses: what the
//! person presses, what is drawn, and a host that has none of it.

mod common;
#[path = "relay_window/controls.rs"]
mod controls;
#[path = "relay_window/legacy.rs"]
mod legacy;
mod relay_common;
#[path = "relay_window/shown.rs"]
mod shown;

#[test]
fn optional_sharing_controls_use_shared_state_and_leave_legacy_hosts_unchanged() {
    relay_common::cases(&[
        (
            "the person shares a document from the window",
            controls::from_nothing_to_a_device,
        ),
        (
            "a wrong address is told and nothing is written",
            controls::a_wrong_address,
        ),
        ("an invitation cancelled in the window is void", controls::cancelled),
        ("a device revoked in the window is out", controls::revoked),
        ("one document off, all off, the helper stopped", controls::off_and_stop),
        (
            "the window follows the command line",
            controls::follows_the_command_line,
        ),
        (
            "Esc and the button close the panel and its code",
            controls::closing_hides_the_code,
        ),
        ("the picture on the page is the code", shown::the_picture_is_the_code),
        ("every state of the helper is told", shown::every_state_is_told),
        ("the words are in the person's language", shown::in_the_persons_language),
        ("devices of one name are told apart", shown::devices_of_one_name),
        ("a host without sharing has no controls", legacy::no_controls),
        ("its page is the same to the pixel", legacy::the_same_page),
    ]);
}
