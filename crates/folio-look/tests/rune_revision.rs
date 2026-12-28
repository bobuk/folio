//! Rune is one set of crates: with two revisions in the build their types do not meet.

use std::collections::BTreeSet;

fn revisions(text: &str, before: &str) -> BTreeSet<String> {
    let lines = text.lines().filter(|l| l.contains("github.com/anomalyco/rune"));
    lines
        .map(|l| {
            let (_, rev) = l.split_once(before).unwrap_or_else(|| panic!("no revision in `{l}`"));
            rev.chars().take_while(char::is_ascii_hexdigit).collect()
        })
        .collect()
}

#[test]
fn every_rune_crate_is_pinned_to_one_full_revision() {
    let manifests = [
        include_str!("../../../Cargo.toml"),
        include_str!("../Cargo.toml"),
        include_str!("../../folio-ui/Cargo.toml"),
        include_str!("../../folio/Cargo.toml"),
    ];
    let pinned: BTreeSet<_> = manifests.iter().flat_map(|m| revisions(m, "rev = \"")).collect();
    assert_eq!(pinned.len(), 1, "different revisions: {pinned:?}");
    assert!(pinned.iter().all(|r| r.len() == 40), "not a full revision: {pinned:?}");
    let locked = revisions(include_str!("../../../Cargo.lock"), "?rev=");
    assert_eq!(locked, pinned, "Cargo.lock has other revisions");
}
