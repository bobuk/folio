//! The commands the docs and the skill show for a change of a block work as they stand there.

use clap::CommandFactory;

use super::*;

/// The command lines of the first code block after `heading`.
fn shown(name: &str, heading: &str) -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join(name)).unwrap();
    let at = text
        .find(heading)
        .unwrap_or_else(|| panic!("{name} has no {heading:?}"));
    let code = text[at..].split("```").nth(1).unwrap();
    code.lines()
        .filter(|l| l.starts_with("folio "))
        .map(str::to_owned)
        .collect()
}

/// The words of a line; quotes join them.
fn args(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, part) in line.split('"').enumerate() {
        if i % 2 == 1 {
            out.push(part.to_owned());
        } else {
            out.extend(part.split_whitespace().map(str::to_owned));
        }
    }
    out.split_off(1)
}

#[rstest]
#[case::commands("docs/commands.md", "## What the agent changed, and why")]
#[case::skill("skills/folio/SKILL.md", "### Say why you change a block")]
fn the_shown_commands_run_as_they_are_written(#[case] name: &str, #[case] heading: &str) {
    let lines = shown(name, heading);
    assert!(lines.len() >= 3, "{lines:?}");
    let p = Plan::new(&format!("{PLAN}\n## Old {{#old}}\n\nKeep it in memory.\n"));
    p.run(&["--as", "person", "pick", "plan.md", "store", "b"]);
    p.run(&["ask", "plan.md", "goal", "Why?"]);
    p.run(&["ask", "plan.md", "later", "--instruction", "Name the risks."]);
    let mut n = 0;
    for line in &lines {
        let mut args = args(&line.replace("<file>", "plan.md"));
        if args.contains(&"<version>".to_owned()) {
            let version = p.version(&args[2]);
            args.iter_mut()
                .filter(|a| *a == "<version>")
                .for_each(|a| a.clone_from(&version));
        }
        let stdin = args.contains(&"-".to_owned()).then_some("Write the reader first.");
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let r = folio(&p.dir.path(), &args, stdin);
        assert_eq!(r.code, 0, "{line}: {}", r.err);
        n += 1;
        let given: usize = p.changes().iter().map(|c| c.reasons.len()).sum();
        assert_eq!(given, n, "{line}");
    }
}

#[test]
fn every_text_for_a_reader_names_the_new_command_and_the_reasons() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cli = folio::cli::Cli::command();
    for name in ["docs/commands.md", "skills/folio/SKILL.md", "CHANGELOG.md"] {
        let text = std::fs::read_to_string(root.join(name)).unwrap();
        assert!(text.contains("folio remove "), "{name}");
        for flag in ["reason", "reason-message", "reason-decision", "reason-choice"] {
            assert!(text.contains(&format!("--{flag}")), "{name} has no --{flag}");
            for command in ["revise", "add", "remove"] {
                let mut all = cli.find_subcommand(command).unwrap().get_arguments();
                assert!(all.any(|a| a.get_long() == Some(flag)), "folio {command} --{flag}");
            }
        }
    }
    for name in ["SPEC.md", "docs/format.md"] {
        let text = std::fs::read_to_string(root.join(name)).unwrap();
        assert!(text.contains("`changes.json`"), "{name}");
    }
}
