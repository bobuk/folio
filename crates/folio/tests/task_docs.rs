//! The docs, the skill and the fixtures about tasks: they say what the command does, the agent only
//! reads, and nothing of a person is in them.

mod common;
mod task_common;

use std::path::{Path, PathBuf};

use clap::{CommandFactory, Parser};
use folio::cli::{Cli, Command};
use folio::commands::tasks::inspect;
use folio_core::markdown::parse;
use folio_core::tasks::Edits;
use serde_json::Value;
use task_common::*;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn file(name: &str) -> String {
    std::fs::read_to_string(root().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The part of `text` under the heading `title`, up to the next one of its level.
fn section(text: &str, title: &str) -> String {
    let at = text
        .find(&format!("\n{title}\n"))
        .unwrap_or_else(|| panic!("no `{title}`"));
    let rest = &text[at + title.len() + 2..];
    rest.split("\n## ").next().unwrap().to_owned()
}

const COMMANDS: &str = "## Tasks from a finished document";

/// The lines of the code blocks that start `folio tasks`.
fn examples(text: &str) -> Vec<Vec<String>> {
    let blocks = text.split("```").skip(1).step_by(2).flat_map(str::lines);
    let ours = blocks.map(|l| l.split(" #").next().unwrap().trim());
    let ours = ours.filter(|l| l.starts_with("folio tasks"));
    ours.map(|l| l.split_whitespace().map(|w| w.replace("<file>", "plan.md")).collect())
        .collect()
}

#[test]
fn every_text_names_the_command_and_its_examples_work() {
    for name in ["docs/commands.md", "skills/folio/SKILL.md", "README.md"] {
        let all = examples(&file(name));
        assert!(!all.is_empty(), "{name}");
        for args in all {
            let cli = Cli::try_parse_from(&args).unwrap_or_else(|e| panic!("{name}: {args:?}: {e}"));
            assert!(
                matches!(cli.command, Some(Command::Tasks { json: true, .. })),
                "{name}: {args:?}"
            );
            let w = world();
            let args: Vec<&str> = args[1..].iter().map(String::as_str).collect();
            assert_eq!(common::folio(w.path(), &args, None).code, 0, "{name}");
        }
    }
    for name in ["SPEC.md", "CHANGELOG.md"] {
        assert!(file(name).contains("folio tasks FILE"), "{name}");
    }
}

#[test]
fn every_part_of_the_json_is_described() {
    let w = world();
    let d = w.at(&issues());
    w.fake.will(&[Act::Make, Act::Refuse("no")]);
    press(&d).unwrap();
    let (json, _) = inspect(&w.file()).unwrap();
    let text = section(&file("docs/commands.md"), COMMANDS);
    let named = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    let mut keys = named(&json);
    keys.retain(|k| !["document", "title"].contains(&k.as_str()));
    keys.extend(named(&json["tasks"][0]).into_iter().filter(|k| k != "merged"));
    keys.extend(["new", "blocked", "sending", "created", "failed", "unresolved"].map(String::from));
    keys.extend(["cycle", "dangling", "unselected"].map(String::from));
    for k in keys {
        assert!(
            text.contains(&format!("`{k}`")) || text.contains(&format!("`{k}[]`")),
            "no `{k}`"
        );
    }
}

#[test]
fn the_record_is_described_as_it_is_written() {
    let w = world();
    press(&w.at(&cm())).unwrap();
    let text = file("docs/format.md");
    assert!(text.contains("| `tasks.json` |") && text.contains("| `tasks.lock` |"));
    let record: Value = serde_json::from_str(&std::fs::read_to_string(w.record()).unwrap()).unwrap();
    for k in record.as_object().unwrap().keys() {
        assert!(text.contains(&format!("`{k}`")), "no `{k}`");
    }
}

#[test]
fn the_example_of_the_steps_gives_the_tasks_it_says() {
    let text = file("docs/format.md");
    let text = text.split("\n## Steps\n").nth(1).unwrap();
    let block = text.split("```markdown\n").nth(1).unwrap().split("```").next().unwrap();
    let first = "## First {#steps}\n\n- Start.\n\n## Store {#store .decision}\n\nWhere?\n\n- [x] Here\n- own:\n\n";
    let doc = parse(&format!(
        "---\nfolio: 1\nstate: done\ndone_at: 1\n---\n\n{first}{block}"
    ))
    .doc;
    let plan = Edits::default().over(&doc);
    let titles: Vec<_> = plan.tasks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["Start", "Build it", "Ask two people to try it"]);
    for t in &plan.tasks[1..] {
        assert_eq!(t.depends_on, [plan.tasks[0].id.clone()]);
        assert_eq!(t.decisions, ["store"]);
    }
}

#[test]
fn only_the_person_creates_and_every_text_says_so() {
    let cli = Cli::command();
    let tasks = cli.find_subcommand("tasks").unwrap();
    let options: Vec<_> = tasks.get_arguments().map(|a| a.get_id().as_str()).collect();
    assert_eq!(
        options,
        ["file", "json", "theme", "mode", "size"],
        "no option gives an approval"
    );
    let skill = file("skills/folio/SKILL.md");
    let never = section(&skill, "## 6. Never");
    assert!(never.contains("Never create the tasks of the document yourself"));
    let done = section(&skill, "## 7. At Done");
    for rule in [
        "only read",
        "Only the person's press",
        "Do not wait for it",
        "`unresolved`",
    ] {
        assert!(done.contains(rule), "the skill does not say «{rule}»");
    }
    let spec = section(&file("SPEC.md"), "## 9. Tasks from a finished document");
    for rule in ["Only a person", "No task twice", "What a step is", "never published"] {
        assert!(spec.contains(rule), "SPEC §9 does not say «{rule}»");
    }
    let commands = section(&file("docs/commands.md"), COMMANDS);
    assert!(commands.contains("created before that press"));
    assert!(file("CHANGELOG.md").contains("Only the person's press creates"));
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for f in std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()) {
        if f.is_dir() {
            files(&f, out);
        } else {
            out.push(f);
        }
    }
}

/// The words around each `@` that are an address of a person.
fn addresses(text: &str) -> Vec<&str> {
    let word = |c: char| !(c.is_ascii_alphanumeric() || "@._-+".contains(c));
    let all = text.split(word).filter_map(|w| Some((w, w.split_once('@')?)));
    let mail = |(name, host): (&str, &str)| !name.is_empty() && host.trim_end_matches('.').contains('.');
    all.filter(|(_, parts)| mail(*parts)).map(|(w, _)| w).collect()
}

#[test]
fn no_person_and_no_secret_is_in_the_files_about_tasks() {
    let mut all: Vec<PathBuf> = ["SPEC.md", "CHANGELOG.md", "README.md"].map(|f| root().join(f)).into();
    for dir in ["crates", "docs", "skills"] {
        files(&root().join(dir), &mut all);
    }
    let about = |p: &PathBuf| {
        let p = p.strip_prefix(root()).unwrap().to_string_lossy().into_owned();
        !p.starts_with("crates") || p.contains("task")
    };
    all.retain(|p| about(p) && !p.extension().is_some_and(|e| e == "png"));
    assert!(all.len() > 30, "{}", all.len());
    // In two parts: this file is one of them.
    let secrets = [
        ["gh", "p_"],
        ["github", "_pat_"],
        ["sk-", "ant-"],
        ["BEGIN ", "PRIVATE"],
    ]
    .map(|p| p.concat());
    let homes = ["home", "Users"].map(|h| format!("/{h}/"));
    for path in all {
        let text = std::fs::read_to_string(&path).unwrap();
        let name = path.display();
        for s in &secrets {
            assert!(!text.contains(s.as_str()), "{name}: {s}");
        }
        let mails = addresses(&text);
        assert!(mails.iter().all(|m| m.ends_with(".example")), "{name}: {mails:?}");
        for home in &homes {
            for rest in text.split(home.as_str()).skip(1) {
                let made_up = rest.starts_with("someone");
                assert!(
                    made_up || !rest.starts_with(|c: char| c.is_ascii_alphanumeric()),
                    "{name}: {rest:.20}"
                );
            }
        }
        let issues = text.split("github.com/").skip(1).filter(|r| r.contains("/issues/"));
        for r in issues
            .filter_map(|r| r.split("/issues/").next())
            .filter(|r| r.len() < 40)
        {
            assert!(
                ["acme/notes"].contains(&r) || r.contains(char::is_whitespace),
                "{name}: {r}"
            );
        }
    }
}
