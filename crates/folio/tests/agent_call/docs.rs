//! The docs say how an agent is bound, allowed and called, and what they show parses.

use std::path::Path;

use clap::Parser;
use folio::cli::{AgentAction, Cli, Command};
use folio::host::binding;
use folio::host::owner::Me;

use super::*;

fn file(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(name);
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The `folio agent bind` lines of the code blocks, a line that ends with `\` with its next one.
fn binds(text: &str) -> Vec<String> {
    let text = text.replace("\\\n", " ");
    let code = text.split("```").skip(1).step_by(2);
    code.flat_map(|b| b.lines().map(str::trim).map(String::from).collect::<Vec<_>>())
        .filter(|l| l.starts_with("folio agent bind "))
        .map(|l| l.split(" #").next().unwrap().to_string())
        .collect()
}

/// The `folio agent bind` commands inside the text, also one that goes on in the next line. What
/// only names the arguments (`[--name N]`) is no example.
fn inline_binds(text: &str) -> Vec<String> {
    let prose: String = text.split("```").step_by(2).collect();
    prose
        .split('`')
        .skip(1)
        .step_by(2)
        .map(|c| c.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|c| c.starts_with("folio agent bind ") && !c.contains('['))
        .collect()
}

#[test]
fn every_bind_example_parses_and_names_each_agent() {
    let mut agents = Vec::new();
    for (name, least) in [("docs/commands.md", 3), ("skills/folio/SKILL.md", 2)] {
        let text = file(name);
        let (found, inline) = (binds(&text), inline_binds(&text));
        assert!(found.len() >= least, "{name}: {found:?}");
        assert!(!inline.is_empty(), "{name}: no example in the text");
        for line in found.into_iter().chain(inline) {
            let args: Vec<String> = line
                .split_whitespace()
                .map(|a| a.trim_matches(['"', '\'']).to_string())
                .collect();
            let cli = Cli::try_parse_from(&args).unwrap_or_else(|e| panic!("{name}: `{line}`: {e}"));
            let Command::Agent {
                action: AgentAction::Bind(b),
            } = cli.command.unwrap()
            else {
                panic!("{line}")
            };
            assert!(
                b.agent != Kind::Other || b.name.is_some(),
                "{name}: `{line}` is refused: it has no --name"
            );
            agents.push(b.agent);
        }
    }
    for a in [Kind::Claude, Kind::Codex, Kind::Other] {
        assert!(agents.contains(&a), "no example binds {a:?}");
    }
}

#[test]
fn the_docs_describe_the_binding_the_consent_the_way_back_and_the_life_of_a_run() {
    let commands = file("docs/commands.md");
    for words in [
        "--conversation",
        "--access read|edit",
        "--deny",
        "--pass-env",
        "folio agent unbind",
        "folio agent binding",
        "folio-agent --protocol=1",
        "\"folio_agent\":1",
        "FOLIO_RUN",
        "copy the request",
        "two minutes",
        "asks again",
        "service",
        "binding.json",
        "consent.json",
        "run.json",
        "log.jsonl",
    ] {
        assert!(commands.contains(words), "docs/commands.md does not say `{words}`");
    }
    let spec = file("SPEC.md");
    for words in [
        "Host::calling",
        "call_agent",
        "stop_agent",
        "`owner`",
        "Consent",
        "Done",
        "run.lock",
        "window.lock",
    ] {
        assert!(spec.contains(words), "SPEC.md does not say `{words}`");
    }
    let skill = file("skills/folio/SKILL.md");
    for words in [
        "folio agent bind",
        "CLAUDE_CODE_SESSION_ID",
        "CODEX_THREAD_ID",
        "`taken`",
        "Never bind",
    ] {
        assert!(skill.contains(words), "the skill does not say `{words}`");
    }
    let log = file("CHANGELOG.md");
    assert!(log.contains("folio agent bind") && log.contains("Host::calling"));
}

/// Every key of the private records is in the table of the docs.
#[test]
fn the_docs_name_every_field_folio_keeps() {
    let w = world();
    let p = w.fake("claude", "claude \"$@\"; exit 3");
    let mut asked = w.asked(Kind::Claude, p);
    asked.pass_env = vec!["ACME_KEY".into()];
    // One that folio makes itself has a key more; the one an agent asks for takes its place.
    let mut own = binding::make(&w.file, &asked, &w.env, w.now()).unwrap();
    own.by_itself = true;
    binding::bind(&w.file, &own, &Me::default()).unwrap();
    let mut kept = w.private();
    assert!(kept.iter().any(|(_, t)| t.contains("\"by_itself\"")), "{kept:?}");
    w.try_bind(&asked).unwrap();
    w.ask("Why?");
    w.later(200);
    assert_eq!(w.run(), Phase::Failed);
    kept.extend(w.private());
    let docs = file("docs/commands.md");
    let mut seen = 0;
    for (path, text) in &kept {
        let whole = serde_json::from_str::<serde_json::Value>(text).map(|v| vec![v]);
        let records = whole.unwrap_or_else(|_| text.lines().map(|l| serde_json::from_str(l).unwrap()).collect());
        for key in records.iter().flat_map(|r| r.as_object().unwrap().keys()) {
            assert!(
                docs.contains(&format!("`{key}`")),
                "{}: `{key}` is not in the docs",
                path.display()
            );
            seen += 1;
        }
    }
    assert!(seen > 20, "{seen}");
}
