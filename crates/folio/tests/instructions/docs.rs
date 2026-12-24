//! The docs and the skill about instructions: their examples do what they say on a real file,
//! and every state, event and field the command prints is described.

use super::*;

fn file(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The part of `text` under the heading `title`, up to the next heading of its level.
fn section<'a>(text: &'a str, title: &str) -> &'a str {
    let at = text
        .find(&format!("\n{title}\n"))
        .unwrap_or_else(|| panic!("no `{title}`"));
    let rest = &text[at + title.len() + 2..];
    rest.split("\n## ").next().unwrap()
}

/// `folio …` lines of the code blocks, as arguments; quotes join words, a comment ends a line.
fn examples(text: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let blocks = text.split("```").skip(1).step_by(2);
    for line in blocks.flat_map(str::lines).map(str::trim_start) {
        let Some(line) = line.strip_prefix("folio ") else {
            continue;
        };
        let mut args = Vec::new();
        for (i, part) in line.split('"').enumerate() {
            if i % 2 == 1 {
                args.push(part.to_string());
                continue;
            }
            let plain = part.split(" #").next().unwrap();
            args.extend(plain.split_whitespace().map(|a| a.replace("<file>", "plan.md")));
        }
        out.push(args);
    }
    out
}

/// A document where `t0002.1` is an open instruction, as the examples have it.
fn as_in_the_examples() -> Doc {
    let d = doc();
    d.ok("ask", &["goal", "Why?"]);
    d.ok("ask", &["steps", "--instruction", "Test the old format."]);
    d
}

#[test]
fn every_example_about_instructions_works_on_a_real_file() {
    let (commands, skill) = (file("docs/commands.md"), file("skills/folio/SKILL.md"));
    for (name, text, least) in [
        ("docs/commands.md", section(&commands, "## Instructions"), 6),
        ("SKILL.md", section(&skill, "## 4. Do each instruction"), 3),
    ] {
        let all = examples(text);
        assert!(all.len() >= least, "{name}: {all:?}");
        for args in all {
            let d = as_in_the_examples();
            let r = folio(
                &d.dir.path(),
                &args.iter().map(String::as_str).collect::<Vec<_>>(),
                None,
            );
            assert_eq!(r.code, 0, "{name}: folio {args:?}: {}", r.err);
            let work = &d.result()["instructions"];
            let state = work[0]["state"].as_str().unwrap();
            let want = match args[0].as_str() {
                "report" if args.contains(&"--not-performed".into()) => "not_performed",
                "report" => "completed",
                "kind" if args.last().unwrap() == "question" => "withdrawn",
                _ => "open",
            };
            assert_eq!(state, want, "{name}: folio {args:?}");
            let given = if args[0] == "ask" { 2 } else { 1 };
            assert_eq!(work.as_array().unwrap().len(), given, "{name}: folio {args:?}");
        }
    }
}

#[test]
fn folio_skill_prints_the_file_byte_for_byte() {
    let d = doc();
    assert_eq!(
        folio(&d.dir.path(), &["skill"], None).out,
        file("skills/folio/SKILL.md")
    );
}

#[test]
fn the_skill_says_how_to_do_an_instruction_and_what_to_take_after_done() {
    let skill = file("skills/folio/SKILL.md");
    let work = section(&skill, "## 4. Do each instruction");
    for rule in [
        "Do the work first, then report",
        "with the reason",
        "Only this report completes",
        "closed thread is still work",
        "`withdrawn`",
        "Exit 5",
        "Never change the kind",
    ] {
        assert!(work.contains(rule), "section 4 does not say «{rule}»");
    }
    let done = section(&skill, "## 7. At Done");
    for rule in [
        "\"remaining\": true",
        "`instructions`",
        "`inherited`",
        "frozen after Done",
        "do not run `folio report`",
    ] {
        assert!(done.contains(rule), "«At Done» does not say «{rule}»");
    }
}

#[test]
fn every_state_event_and_field_is_described() {
    let texts = ["SPEC.md", "docs/commands.md", "docs/format.md"].map(|n| (n, file(n)));
    for (name, text) in &texts {
        for state in ["open", "completed", "not_performed", "withdrawn"] {
            let said = text.contains(&format!("`{state}`")) || text.contains(&format!("`state.1={state}`"));
            assert!(said, "{name}: `{state}`");
        }
        assert!(text.contains("inherited"), "{name}: messages with no kind");
    }
    let skill = ("SKILL.md", file("skills/folio/SKILL.md"));
    for (name, text) in [&texts[0], &texts[1], &skill] {
        for word in [
            "instruction",
            "kind_changed",
            "withdrawn",
            "activation",
            "instructions",
            "inherited",
        ] {
            assert!(text.contains(&format!("`{word}`")), "{name}: `{word}`");
        }
        assert!(text.contains("remaining"), "{name}: the label of work still to do");
    }
    for word in ["folio kind FILE MSG question|instruction", "folio report FILE --to MSG"] {
        for name in ["SPEC.md", "CHANGELOG.md"] {
            assert!(file(name).contains(word), "{name}: `{word}`");
        }
    }
}

#[test]
fn the_examples_of_the_file_format_read_with_no_problem() {
    let text = file("docs/format.md");
    let whole = text
        .split("```markdown\n")
        .nth(1)
        .unwrap()
        .split("\n```")
        .next()
        .unwrap();
    let d = doc_of(&format!("{whole}\n"));
    d.ok("check", &[]);
    assert_eq!(d.result()["instructions"][0]["state"], "completed");

    // Each row of the table and each example in the words, with the kind that goes with it.
    let part = section(&text, "## Instructions");
    let codes = part.split('`').skip(1).step_by(2);
    let mut read = 0;
    for code in codes.filter(|c| c.contains("state.1=")) {
        let last = code.split_whitespace().last().unwrap();
        let mut attrs = code.to_string();
        if !attrs.contains("kind=") {
            let kind = if last.ends_with("withdrawn") {
                "question"
            } else {
                "instruction"
            };
            attrs = format!("kind={kind} {attrs}");
        }
        if last.contains("performed") || last.contains("completed") {
            attrs += " report.1=\"Words.\"";
        }
        let d = doc_of(&format!("{DOC}\nq> {{#t0001.1 {attrs}}}\nq> Add an index.\n"));
        let r = d.run("check", &[]);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{attrs}: {}", r.out);
        let state = last.split(['=', ',']).next_back().unwrap();
        assert_eq!(d.result()["instructions"][0]["state"], state, "{attrs}");
        read += 1;
    }
    assert!(read >= 6, "{read}");
}
