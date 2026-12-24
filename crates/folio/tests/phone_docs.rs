#![cfg(unix)]
//! docs/phone.md and what else is said about the page is so: its commands run as they are written,
//! its links lead somewhere, one revision of the client is named everywhere, and nothing of a
//! person is in the files of the page.
//!
//! It needs `cargo`, `node` and `npm`, and fails when one is not there.

mod common;
#[allow(dead_code)]
#[path = "relay_lifecycle/computer.rs"]
mod computer;
#[path = "phone_docs/neutral.rs"]
mod neutral;
mod relay_common;
#[path = "phone_docs/runs.rs"]
mod runs;
#[path = "phone_docs/says.rs"]
mod says;
#[allow(dead_code)]
#[path = "relay_transport/service.rs"]
mod service;

use std::path::{Path, PathBuf};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

pub fn file(name: &str) -> String {
    std::fs::read_to_string(root().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The part of `text` under `heading`, up to the next one of its level or above.
pub fn section(text: &str, heading: &str) -> String {
    let level = heading.split(' ').next().unwrap().len();
    let at = text.find(&format!("\n{heading}\n"));
    let rest = &text[at.unwrap_or_else(|| panic!("no `{heading}`")) + heading.len() + 2..];
    let mut code = false;
    let mut out = Vec::new();
    for line in rest.lines() {
        code ^= line.starts_with("```");
        let marks = line.bytes().take_while(|b| *b == b'#').count();
        if !code && (1..=level).contains(&marks) && line.as_bytes().get(marks) == Some(&b' ') {
            break;
        }
        out.push(line);
    }
    out.join("\n")
}

#[test]
fn browser_documentation_matches_the_page_and_uses_public_examples() {
    relay_common::cases(&[
        ("the design tells what the page does", says::the_design),
        ("the guide has all its parts", says::the_guide),
        ("the calls of the page are those of the API", says::the_calls),
        ("one revision of the client", says::one_revision),
        ("the changelog tells it", says::the_changelog),
        ("every local link leads somewhere", says::links),
        ("the page is built and served as the guide says", runs::build_and_serve),
        ("the service file of the guide starts it", runs::the_service_file),
        ("the example is the document of the guide", runs::the_example),
        ("nothing of a person, no secret, no long file", neutral::the_files),
        ("the check finds what is not neutral", neutral::it_finds_them),
    ]);
}
