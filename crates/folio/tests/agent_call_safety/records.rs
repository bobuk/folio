//! What folio keeps of a call: only the fields of the docs, and no word of the agent, no value of
//! the environment and no history of its conversation.

use super::*;

/// Secrets in the environment, in the agent's words and in its errors: folio keeps none of them.
#[test]
fn nothing_the_agent_or_the_environment_said_is_kept_anywhere() {
    const SECRETS: [&str; 6] = [
        "SENTINEL-env-5b1c",
        "SENTINEL-key-77aa",
        "SENTINEL-history-90de",
        "SENTINEL-stderr-31f0",
        "SENTINEL-result-c4d2",
        "SENTINEL-login-e8e8",
    ];
    let mut w = world();
    w.env.insert("ACME_KEY".into(), SECRETS[0].into());
    w.env.insert("ANTHROPIC_API_KEY".into(), SECRETS[1].into());
    w.env.insert("OTHER_SECRET".into(), "SENTINEL-never-passed".into());
    let says = format!(
        "claude \"$@\"
         echo '{{\"type\":\"assistant\",\"message\":{{\"content\":\"{} '$ACME_KEY' '$ANTHROPIC_API_KEY'\"}}}}'
         echo 'plain {}'; echo \"{} $ACME_KEY\" >&2",
        SECRETS[2], SECRETS[2], SECRETS[3]
    );
    let result = format!(
        "echo '{{\"type\":\"result\",\"is_error\":true,\"result\":\"{}\"}}'; exit 1",
        SECRETS[4]
    );
    let login = format!("echo \"Not logged in {}\" >&2; exit 1", SECRETS[5]);
    let program = w.fake("claude", &says);
    let mut asked = w.asked(Kind::Claude, program);
    asked.pass_env = vec!["ACME_KEY".into()];
    w.try_bind(&asked).unwrap();

    let clean = |when: &str| {
        let kept = w.persisted();
        let has = |name: &str| kept.iter().any(|(p, _)| p.ends_with(name));
        assert!(has("binding.json"), "{when}: the storage was not read");
        for name in ["consent.json", "run.json", "log.jsonl", "plan.status.json"] {
            assert!(when == "bound" || has(name), "{when}: no {name}");
        }
        for (path, text) in kept.iter().chain([&(w.file.clone(), w.text())]) {
            assert!(!text.contains("SENTINEL"), "{when}: {}:\n{text}", path.display());
        }
    };
    clean("bound");
    let mut n = 0;
    for (when, behaviour, end) in [
        ("answered", "answer_all", Phase::Finished),
        ("failed", result.as_str(), Phase::Failed),
        ("not signed in", login.as_str(), Phase::Failed),
        ("called again", "answer_all", Phase::Finished),
    ] {
        n += 1;
        w.behave("claude", &format!("{says}\n{behaviour}"));
        w.ask("Why?");
        w.later(200);
        assert_eq!(w.run(), end, "{when}");
        clean(when);
    }
    w.pipe("claude", "never");
    w.behave("claude", &format!("{says}\nread x < \"$here/never\""));
    w.ask("Why?");
    w.later(200);
    w.call().unwrap();
    clean("allowed");
    let mut r = w.runner();
    w.until(&mut r, |r| r.phase() == Phase::Working);
    clean("working");
    w.calls().stop(&w.file).unwrap();
    assert_eq!(w.to_end(&mut r), Phase::Stopped);
    drop(r);
    w.calling();
    clean("stopped and opened again");

    let got = w.recorded("claude", "env.1");
    assert!(
        got.contains(SECRETS[0]) && got.contains(SECRETS[1]),
        "the fakes did have them"
    );
    assert!(
        !got.contains("SENTINEL-never-passed"),
        "a variable nobody named went to the agent"
    );
    assert_eq!(w.starts("claude"), n + 1);
}

#[test]
fn the_records_have_only_the_fields_of_the_docs_and_the_document_has_none() {
    let w = waiting();
    let mut asked = w.asked(Kind::Claude, w.binding().program.into());
    asked.pass_env = vec![];
    w.try_bind(&asked).unwrap();
    assert_eq!(w.run(), Phase::Finished);
    w.behave("claude", "claude \"$@\"; exit 7");
    w.ask("And then?");
    w.later(200);
    assert_eq!(w.run(), Phase::Failed);
    let fields = |name: &str| -> &[&str] {
        match name {
            "binding.json" => &[
                "folio_binding",
                "document",
                "agent",
                "name",
                "program",
                "directory",
                "conversation",
                "access",
                "denied",
                "pass_env",
                "bound_at",
            ],
            "consent.json" => &[
                "folio_consent",
                "document",
                "program",
                "directory",
                "access",
                "conditions",
                "at",
            ],
            "run.json" => &[
                "folio_run",
                "document",
                "id",
                "phase",
                "new_conversation",
                "since",
                "at",
                "starts",
                "failure",
                "code",
            ],
            "log.jsonl" => &["at", "run", "phase", "failure", "code"],
            "run.lock" | "window.lock" => &[],
            other => panic!("folio keeps {other}"),
        }
    };
    let mut names = Vec::new();
    for (path, text) in w.persisted().iter().filter(|(p, _)| p.starts_with(w.home().path())) {
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        let lines: Vec<&str> = if name == "log.jsonl" {
            text.lines().collect()
        } else {
            vec![text]
        };
        for v in lines
            .iter()
            .filter(|l| !l.is_empty())
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
        {
            for key in v.as_object().unwrap().keys() {
                assert!(fields(&name).contains(&key.as_str()), "{name} has `{key}`");
            }
        }
        names.push(name);
    }
    names.sort();
    assert_eq!(
        names,
        ["binding.json", "consent.json", "log.jsonl", "run.json", "run.lock"]
    );
    let b: Binding = w.binding();
    for words in [
        b.program.as_str(),
        CLAUDE,
        &w.consent().unwrap().conditions,
        &w.record().unwrap().id,
        "Claude Code",
    ] {
        assert!(!w.text().contains(words), "`{words}` is in the document");
    }
}
