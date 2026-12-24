//! What the docs say of notifications is what folio does, and nothing of a person is there.

use std::path::{Path, PathBuf};

use folio::notifications::APP_ID;
use folio::notifications::linux::Launcher;
use folio_ui::{Lang, NotificationMode, texts};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn file(name: &str) -> String {
    std::fs::read_to_string(root().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The part under a heading, with every run of spaces as one.
fn section(name: &str, heading: &str) -> String {
    let text = file(name);
    let level = heading.split(' ').next().unwrap().len();
    let mut lines = text.lines().skip_while(|l| *l != heading);
    assert!(lines.next().is_some(), "{name} has no {heading}");
    let ends = |l: &str| l.starts_with('#') && l.split(' ').next().unwrap().len() <= level;
    let part: Vec<&str> = lines.take_while(|l| !ends(l)).collect();
    part.join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

const SPEC: (&str, &str) = ("SPEC.md", "### 7.1. Notifications and the badge");
const COMMANDS: (&str, &str) = ("docs/commands.md", "## Notifications");
const CHANGELOG: (&str, &str) = ("CHANGELOG.md", "## Unreleased");

fn has(place: (&str, &str), words: &[&str]) {
    let text = section(place.0, place.1);
    for w in words {
        assert!(text.contains(w), "{} says nothing of «{w}»", place.0);
    }
}

/// The words of a mode in the window.
fn name(mode: NotificationMode) -> String {
    texts::t(Lang::En, &format!("notify_{}", mode.code())).to_owned()
}

#[test]
fn every_mode_is_named_as_in_the_window() {
    for mode in NotificationMode::EVERY {
        let name = &name(mode);
        for place in [SPEC, COMMANDS, CHANGELOG] {
            has(place, &[name]);
        }
    }
    let default = name(NotificationMode::default());
    has(SPEC, &[&format!("{default} (the default")]);
    has(COMMANDS, &[&format!("{default} (the default)")]);
    has(CHANGELOG, &[&format!("{default} (the default)")]);
}

#[test]
fn the_docs_say_what_the_badge_counts_and_where_a_press_leads() {
    has(
        SPEC,
        &[
            "decisions that wait, and open threads with a new answer",
            "edits do not count",
        ],
    );
    has(
        COMMANDS,
        &[
            "Edits do not count",
            "the open threads with an answer you did not look at",
        ],
    );
    has(
        CHANGELOG,
        &["waiting decisions and answers you did not read, in all open documents"],
    );
    let order = "a decision that waits, else an answer that was not read, else an edit";
    has(SPEC, &[order, "What was typed and not sent stays"]);
    has(
        COMMANDS,
        &["the first decision that waits, else to a new answer, else to an edit"],
    );
}

#[test]
fn the_limits_of_both_systems_are_named() {
    let dock = Launcher::INTERFACE;
    let desktop = format!("{APP_ID}.desktop");
    has(
        COMMANDS,
        &[
            "org.freedesktop.Notifications",
            dock,
            "Wayland",
            "A notification of a closed window opens nothing",
            &desktop,
            "System Settings",
            "app/folio.app",
        ],
    );
    assert_eq!(Launcher::of(1).app, format!("application://{desktop}"));
    has(COMMANDS, &["--example background_notification"]);
    has(CHANGELOG, &["--example background_notification"]);
}

#[test]
fn the_agent_skill_has_no_part_of_it() {
    let skill = file("skills/folio/SKILL.md").to_lowercase();
    assert!(!skill.contains("notification") && !skill.contains("badge"));
}

/// Home folders and addresses, the usual ways to give somebody away.
fn private(text: &str) -> Vec<&str> {
    let homes = ["Users", "home"].map(|h| format!("/{h}/"));
    let edge = |c: char| c.is_whitespace() || "\"'`()<>,;".contains(c);
    let bad = |w: &&str| {
        let address = w.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.'));
        address || homes.iter().any(|h| w.contains(h.as_str()))
    };
    text.split(edge).filter(bad).collect()
}

#[test]
fn nothing_of_a_person_is_in_the_texts_the_tests_and_the_example() {
    let address = ["me", "mail.example"].join("@");
    assert_eq!(
        private(&format!("a {address} b")).len(),
        1,
        "the check finds an address"
    );
    for place in [SPEC, COMMANDS, CHANGELOG] {
        assert_eq!(private(&section(place.0, place.1)), Vec::<&str>::new(), "{}", place.0);
    }
    let mut files = vec![
        "crates/folio/examples/background_notification.rs".into(),
        "crates/folio/src/notifications.rs".into(),
        "crates/folio-ui/src/notifications.rs".into(),
    ];
    for dir in [
        "crates/folio/tests/notifications",
        "crates/folio-ui/tests/notifications",
        "crates/folio/src/notifications",
    ] {
        let all = std::fs::read_dir(root().join(dir)).unwrap().map(|e| e.unwrap());
        files.extend(
            all.filter(|e| e.path().is_file())
                .map(|e| format!("{dir}/{}", e.file_name().display())),
        );
    }
    for f in files {
        assert_eq!(private(&file(&f)), Vec::<&str>::new(), "{f}");
    }
}
