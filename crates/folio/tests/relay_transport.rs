#![cfg(unix)]
//! The whole way of a shared document (SPEC §10): the real service of blindrelay with a page, the
//! real folio with its helper, and blindrelay's npm client in that page. And the rule that none
//! of it is in folio-core.
//!
//! It needs `cargo`, `node` and `npm`, and says so when one is not there.

mod common;
#[allow(dead_code)]
#[path = "relay_lifecycle/computer.rs"]
mod computer;
#[path = "relay_transport/guide.rs"]
mod guide;
#[path = "relay_transport/page.rs"]
mod page;
#[path = "relay_transport/pure.rs"]
mod pure;
mod relay_common;
#[path = "relay_transport/service.rs"]
mod service;
#[path = "relay_transport/talk.rs"]
mod talk;
#[allow(dead_code)]
#[path = "relay_transport/wire.rs"]
mod wire;

#[test]
fn relay_serves_the_page_and_carries_only_sealed_folio_messages() {
    relay_common::cases(&[
        (
            "two pages read, ask and hear the computer; the service sees none of it",
            talk::sealed,
        ),
        ("what is asked of a computer that is away is not kept", talk::away),
        (
            "the watch on the service finds what is not sealed",
            wire::it_finds_what_is_open,
        ),
        ("the commands of the guide work as they stand", guide::its_commands_work),
        ("the guide has all its parts", guide::its_parts),
        ("the guide names every call, action and refusal", guide::its_api),
        ("one revision of blindrelay everywhere", guide::one_revision),
    ]);
}

#[test]
fn core_has_no_network_or_io_dependencies_or_usage() {
    relay_common::cases(&[
        ("folio-core depends on reviewed crates only", pure::deps::of_folio_core),
        (
            "a crate that is not reviewed is found on every way in",
            pure::deps::finds_every_way_in,
        ),
        (
            "folio-core uses the pure parts of std only",
            pure::source::of_folio_core,
        ),
        (
            "files and network are found under every name",
            pure::source::finds_every_name,
        ),
        ("what is pure or a test passes", pure::source::lets_pure_code_be),
    ]);
}
