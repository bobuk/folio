//! The skill and the docs say what the command does: every command they show parses, the
//! changed parts are described, and nothing private is in them.

use std::path::{Path, PathBuf};

use clap::{CommandFactory, Parser};
use folio::cli::Cli;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn file(name: &str) -> String {
    std::fs::read_to_string(root().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The words of a shell line up to a comment, a pipe or a redirect; quotes join words.
fn words(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut quoted = false;
    let mut open = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                if !open {
                    out.push(String::new());
                    open = true;
                }
            }
            ' ' if !quoted => open = false,
            _ => {
                if !open {
                    out.push(String::new());
                    open = true;
                }
                out.last_mut().unwrap().push(c);
            }
        }
    }
    let end = out
        .iter()
        .position(|w| w.starts_with('#') || w.starts_with("<<") || w == "<" || w == "|");
    out.truncate(end.unwrap_or(out.len()));
    out
}

/// folio's command lines in the code blocks of a text, with its placeholders filled.
fn commands(text: &str) -> Vec<String> {
    let mut code = false;
    let mut out = Vec::new();
    for l in text.lines() {
        if l.trim_start().starts_with("```") {
            code = !code;
        } else if code {
            let l = l.trim_start().trim_start_matches("Monitor: ");
            if l.starts_with("folio ") {
                let l = l
                    .replace("<file>", "/work/app/.folio/plan.md")
                    .replace("<last id>", "7");
                let l = l.replace("<version>", &"0".repeat(32));
                out.push(l.replace("<cursor>", "7"));
            }
        }
    }
    out
}

#[test]
fn every_command_in_the_skill_and_the_docs_parses() {
    for (name, least) in [("skills/folio/SKILL.md", 12), ("docs/commands.md", 3), ("README.md", 8)] {
        let found = commands(&file(name));
        assert!(found.len() >= least, "{name}: {found:#?}");
        for c in found {
            let args = words(&c);
            assert!(
                !args.iter().any(|w| w.starts_with('<')),
                "{name}: a placeholder is left in `{c}`"
            );
            if let Err(e) = Cli::try_parse_from(&args) {
                panic!("{name}: `{c}`: {e}");
            }
        }
    }
}

#[test]
fn every_row_of_the_command_table_names_a_command_and_its_flags() {
    let cli = Cli::command();
    let table = file("docs/commands.md");
    let rows: Vec<&str> = table.lines().filter(|l| l.starts_with("| `folio ")).collect();
    let mut seen = Vec::new();
    for row in rows {
        let synopsis = row.split('`').nth(1).unwrap().replace("\\|", "|");
        let names = synopsis.split(' ').nth(1).unwrap();
        for name in names.split('|') {
            let cmd = cli.find_subcommand(name).unwrap_or_else(|| panic!("no `folio {name}`"));
            seen.push(name.to_string());
            for flag in synopsis.split(|c: char| !c.is_ascii_alphanumeric() && c != '-') {
                let Some(flag) = flag.strip_prefix("--") else { continue };
                let has = |c: &clap::Command| c.get_arguments().any(|a| a.get_long() == Some(flag));
                assert!(
                    has(cmd) || cmd.get_subcommands().any(has),
                    "`folio {name}` has no --{flag}"
                );
            }
        }
    }
    for c in cli.get_subcommands().filter(|c| c.get_name() != "help") {
        assert!(
            seen.iter().any(|s| s == c.get_name()),
            "`folio {}` is not in the table",
            c.get_name()
        );
    }
}

#[test]
fn the_skill_built_in_tells_the_agent_each_step() {
    let skill = folio::agent::SKILL;
    assert_eq!(skill, file("skills/folio/SKILL.md"));
    for step in [
        "folio working <file> --block store --event 7 ",
        "--event 7 --rewrite steps",
        "--event 7 --complete",
        "at once, for every pick",
        "always, also with no edits",
        "run every long command",
        "--resume <last id>",
        "folio wait <file> --since <cursor> --json",
        "\"again\": true",
    ] {
        assert!(skill.contains(step), "the skill does not say `{step}`");
    }
}

#[test]
fn the_changed_files_and_rules_are_described() {
    let status_keys = [
        "watcher",
        "delivered",
        "acked",
        "working",
        "picks",
        "rewrites",
        "active",
    ];
    for name in ["SPEC.md", "docs/format.md"] {
        let text = file(name);
        for key in status_keys {
            assert!(text.contains(&format!("`{key}`")), "{name} does not describe `{key}`");
        }
        assert!(text.contains("`status.json`") && text.contains("last_seen"));
        assert!(
            text.contains("One `[x]`") || text.contains("one `[x]`"),
            "{name}: own answers"
        );
    }
    assert!(!file("SPEC.md").contains(".sock"), "the status goes over no socket");
    for name in ["SPEC.md", "docs/commands.md", "CHANGELOG.md"] {
        let text = file(name);
        assert!(
            text.contains("--block ID --event N [--rewrite BLOCK]... [--complete]"),
            "{name}"
        );
        assert!(text.contains("\"again\": true"), "{name}");
    }
}

#[test]
fn the_parts_of_a_decision_are_described_with_what_the_agent_reads() {
    let docs = ["SPEC.md", "docs/format.md", "docs/commands.md", "skills/folio/SKILL.md"];
    for name in docs {
        let text = file(name);
        for part in folio_core::PartKind::ALL {
            assert!(text.contains(part.name()), "{name} does not name {part}");
        }
    }
    for name in ["SPEC.md", "docs/commands.md", "CHANGELOG.md", "skills/folio/SKILL.md"] {
        assert!(file(name).contains("`part_text`"), "{name}");
    }
}

/// Text files of the repository that this kind of change touches.
fn texts(dir: &Path, out: &mut Vec<PathBuf>) {
    for f in std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()) {
        let kind = f.extension().and_then(|e| e.to_str()).unwrap_or("");
        if f.is_dir() {
            texts(&f, out);
        } else if ["md", "rs", "toml", "snap"].contains(&kind) {
            out.push(f);
        }
    }
}

#[test]
fn no_file_names_a_folder_of_a_person() {
    let mut all: Vec<PathBuf> = ["SPEC.md", "CHANGELOG.md", "README.md"].map(|f| root().join(f)).into();
    for dir in ["crates", "docs", "skills"] {
        texts(&root().join(dir), &mut all);
    }
    assert!(all.len() > 80, "{}", all.len());
    for path in all {
        let text = std::fs::read_to_string(&path).unwrap();
        for home in ["home", "Users"].map(|h| format!("/{h}/")) {
            for (at, _) in text.match_indices(&home) {
                let rest = &text[at + home.len()..];
                let someone = rest.starts_with("someone");
                let named = !someone && rest.starts_with(|c: char| c.is_ascii_alphanumeric());
                assert!(!named, "{}: a home folder: {home}{:.20}", path.display(), rest);
            }
        }
    }
}
