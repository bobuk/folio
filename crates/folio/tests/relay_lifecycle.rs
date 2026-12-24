#![cfg(unix)]
//! One helper for one person (SPEC §10): the real command starts it, a real process does the
//! work, and it is there exactly as long as a document is shared. Each case has a home, a service
//! and a helper of its own.

mod common;
#[path = "relay_lifecycle/computer.rs"]
mod computer;
#[path = "relay_lifecycle/ends.rs"]
mod ends;
#[path = "relay_lifecycle/line.rs"]
mod line;
mod relay_common;
#[path = "relay_lifecycle/starts.rs"]
mod starts;

#[test]
fn sharing_controls_one_helper_independently_of_windows() {
    relay_common::cases(&[
        ("a new home starts nothing", starts::a_new_home_starts_nothing),
        ("asked many times at once one helper starts", starts::many_at_once),
        ("one helper serves several documents", starts::several_documents),
        ("it lives on when its starter is gone", starts::its_starter_is_gone),
        ("nobody starts it by hand", starts::nobody_starts_it_by_hand),
        ("the last document ends it", ends::the_last_document),
        ("stop turns all access off", ends::stop),
        ("a helper that does not end is killed", ends::one_that_hangs),
        ("one that was killed comes back with its rights", ends::killed),
        ("the command waits until a device is out", ends::revoked_by_command),
        ("a lost connection is told and comes back", line::lost_and_back),
        ("another service takes over", line::another_service),
        ("with no service the document goes on", line::the_document_goes_on),
        ("an address with TLS speaks TLS", line::tls),
        #[cfg(target_os = "linux")]
        ("it listens on nothing", line::it_listens_on_nothing),
        ("the commands show what is", starts::the_commands_show_what_is),
    ]);
}
