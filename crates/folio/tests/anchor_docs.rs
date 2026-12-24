//! The docs about threads that follow their words: the limits, what is written when, what is
//! refused, and the line of the changelog say what folio does.

mod common;

use std::path::Path;

use common::{folio, sandbox};
use folio_core::lookup;
use folio_core::markdown::parse;

fn file(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(name);
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The part of `text` under the heading `title`, its line breaks as spaces.
fn section(text: &str, title: &str) -> String {
    let at = text
        .find(&format!("\n{title}\n"))
        .unwrap_or_else(|| panic!("no `{title}`"));
    let rest = &text[at + title.len() + 2..];
    let own = rest.split("\n## ").next().unwrap();
    own.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The same where an example has headings of its own.
fn between(text: &str, from: &str, to: &str) -> String {
    let own = text.split(from).nth(1).unwrap().split(to).next().unwrap();
    own.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn says(name: &str, text: &str, rules: &[&str]) {
    for rule in rules {
        assert!(text.contains(rule), "{name} does not say «{rule}»");
    }
}

const WORDS: &str = "## Where a thread's words are found";

#[test]
fn the_limits_in_the_docs_are_the_ones_in_the_code() {
    let text = file("docs/format.md");
    let rows = [
        ("`SAME_CONTEXT`", lookup::SAME_CONTEXT.to_string()),
        (
            "`LONG_WORDS`, `LONG_LETTERS`",
            format!("{}, {}", lookup::LONG_WORDS, lookup::LONG_LETTERS),
        ),
        ("`SURE_LETTERS`", lookup::SURE_LETTERS.to_string()),
        ("`EDITED_WORDS`", lookup::EDITED_WORDS.to_string()),
        ("`EDITED_CONTEXT`", lookup::EDITED_CONTEXT.to_string()),
        ("`MOVED_CONTEXT`", lookup::MOVED_CONTEXT.to_string()),
        ("`MOVED_LETTERS`", lookup::MOVED_LETTERS.to_string()),
        ("`MOVED_EDITED`", lookup::MOVED_EDITED.to_string()),
        ("`MOVED_EDITED_LETTERS`", lookup::MOVED_EDITED_LETTERS.to_string()),
        ("`LEAD`", lookup::LEAD.to_string()),
    ];
    for (name, value) in &rows {
        assert!(
            text.contains(&format!("\n| {name} | {value} | ")),
            "{name} is not {value}"
        );
    }
    let table = text.split("| Limit | Value | What it means |").nth(1).unwrap();
    let written = table.lines().skip(2).take_while(|l| l.starts_with('|')).count();
    assert_eq!(written, rows.len(), "a limit the code does not have");
}

#[test]
fn the_docs_say_what_is_written_when_and_what_is_refused() {
    let format = section(&file("docs/format.md"), WORDS);
    says(
        "docs/format.md",
        &format,
        &[
            "`at=` never chooses between two places",
            "the person says where such a thread belongs",
            "Opening a file writes nothing",
            "The next save, of any op, writes the certain places down",
            "An uncertain quote stays as it was",
            "`status=stale` for good",
            "cannot be accepted before the thread has a place again",
            "a reply the other side wrote both stay",
        ],
    );
    let spec = file("SPEC.md");
    says(
        "SPEC §2",
        &section(&spec, "## 2. The model"),
        &[
            "the offsets never choose",
            "`suggestion.anchor`",
            "`Reanchor` with `base` is refused",
        ],
    );
    says(
        "SPEC §3",
        &between(&spec, "\n## 3. ", "\n## 4. "),
        &["reading a file writes nothing", "Done documents stay as they are"],
    );
    says(
        "SPEC §7",
        &section(&spec, "## 7. The window (folio-ui)"),
        &[
            "`Host::threads_beside`, off by default",
            "changes nothing; when the text changed",
        ],
    );
    says(
        "the skill",
        &section(&file("skills/folio/SKILL.md"), "## 3. Answer each question"),
        &["A thread follows its words", "the person must choose the place by hand"],
    );
    let log = section(&file("CHANGELOG.md"), "## Unreleased");
    says(
        "CHANGELOG.md",
        &log,
        &[
            "A thread stays with its words",
            "it does not guess",
            "Threads stand beside their words",
            "Opening a file writes nothing",
            "`Host::threads_beside`, off by default",
        ],
    );
}

const PLAN: &str = "---\nfolio: 1\n---\n\n## Goal {#goal}\n\nThe garden gets a pond in the first spring month.\n\n## Work {#work}\n\nTwo people dig on Saturday.\n";
const POND: &str = "The garden gets a pond in the first spring month.";

/// The commands do what docs/commands.md says about a quote that moved, and one with no place.
#[test]
fn the_commands_work_as_the_docs_say() {
    let text = section(&file("docs/commands.md"), "## Threads whose words moved");
    let rules = [
        "`check` and `show` only read",
        "(exit 5)",
        "(exit 4)",
        "«Choose its place»",
        "«Move»",
    ];
    says("docs/commands.md", &text, &rules);
    for (key, words) in [
        ("reattach", "Choose its place"),
        ("reattach_confirm", "Move"),
        ("cancel", "Cancel"),
    ] {
        assert_eq!(folio_ui::texts::t(folio_ui::Lang::En, key), words);
    }

    let computer = sandbox();
    let dir = computer.path();
    let plan = dir.join("plan.md");
    let run = |args: &[&str]| folio(&dir, args, None);
    std::fs::write(&plan, PLAN).unwrap();
    assert_eq!(
        run(&["ask", "plan.md", "goal", "--quote", "gets a pond", "How deep?"]).code,
        0
    );
    let suggest = |base: &str| {
        run(&[
            "suggest",
            "plan.md",
            "--to",
            "t0001.1",
            "--base",
            base,
            "gets two ponds",
        ])
        .code
    };
    let version = |block: &str| {
        let text = std::fs::read_to_string(&plan).unwrap();
        parse(&text).doc.block(block).unwrap().content_version().to_string()
    };
    assert_eq!(suggest(&version("goal")), 0);

    let also = ["reply", "plan.md", "--to", "t0001", "How long?"];
    assert_eq!(run(&also).code, 0);

    // The words go to the other block.
    let read = || std::fs::read_to_string(&plan).unwrap();
    std::fs::write(
        &plan,
        read()
            .replacen(POND, "Nothing.", 1)
            .replacen("on Saturday.", &format!("on Saturday.\n\n{POND}"), 1),
    )
    .unwrap();
    let before = read();
    let pending = run(&["pending", "plan.md", "--json"]);
    assert!(
        pending.out.contains("\"block\":\"work\"") || pending.out.contains("\"block\": \"work\""),
        "{}",
        pending.out
    );
    run(&["check", "plan.md"]);
    run(&["show", "plan.md"]);
    assert_eq!(run(&["accept", "plan.md", "s0001"]).code, 5);
    assert_eq!(read(), before, "a command that reads, or a refused one, wrote");
    assert_eq!(run(&["reply", "plan.md", "--to", "t0001", "And how wide?"]).code, 0);
    assert_eq!(parse(&read()).doc.threads[0].block(), "work");

    // Now they are gone: the suggestion made for the text of now has no place.
    std::fs::write(&plan, read().replacen(POND, "Nothing here.", 1)).unwrap();
    assert_eq!(suggest(&version("work")), 0);
    let before = read();
    assert_eq!(run(&["accept", "plan.md", "s0002"]).code, 4);
    let check = run(&["check", "plan.md"]);
    assert!(
        format!("{}{}", check.out, check.err).contains("t0001"),
        "check says nothing of it"
    );
    assert_eq!(read(), before);
}
