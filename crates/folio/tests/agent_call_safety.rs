//! What may start and what is kept: consent to exact conditions, limits the program is really
//! started with, files that try to give a command, and no secret in anything folio writes.
#![cfg(all(unix, feature = "window"))]

mod common;
#[path = "agent_call_safety/records.rs"]
mod records;

use std::path::Path;

use common::calls::*;
use folio::host::binding::{Access, Binding, Kind};
use folio::host::call::{Phase, Reason};
use folio_ui::{Action, Call, CallError, Offer, Unfit};
use rstest::rstest;
use serde_json::{Value, json};

const TAKES: &str = "claude \"$@\"; answer_all";

/// A document with a fake Claude Code and a question that waited too long.
fn waiting() -> World {
    let w = world();
    w.claude(TAKES);
    w.ask("Why?");
    w.later(200);
    w
}

fn edit(path: &Path, change: impl FnOnce(&mut Value)) {
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    change(&mut v);
    std::fs::write(path, v.to_string()).unwrap();
}

#[test]
fn nothing_starts_before_the_person_allows_the_program_the_folder_and_the_rights() {
    let w = waiting();
    let t = w.terms();
    assert_eq!(
        (t.agent.as_str(), t.program.clone()),
        ("Claude Code", w.binding().program.into())
    );
    assert_eq!(t.directory, w.work);
    assert_eq!(
        t.actions[..3],
        [Action::ReadFolder, Action::EditFolder, Action::Commands]
    );
    assert_eq!(w.call_with(false, false), Err(CallError::Changed));
    assert!(w.consent().is_none() && w.record().is_none() && w.held.lock().unwrap().is_empty());
    assert!(w.status().owner.is_none(), "a refusal took the document");
    assert_eq!(w.starts("claude"), 0);

    assert_eq!(w.run(), Phase::Finished);
    assert_eq!(w.consent().unwrap().conditions, t.mark);
    w.ask("And then?");
    w.later(200);
    w.call_with(false, false).expect("the same conditions were allowed");
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
}

#[test]
fn consent_is_for_one_document() {
    let w = waiting();
    assert_eq!(w.run(), Phase::Finished);
    let other = w.work.join("other.md");
    std::fs::copy(&w.file, &other).unwrap();
    let other = w.home().doc(&other).unwrap();
    assert_eq!(w.calls().calling(&other).offer, Offer::Unknown);
    let link = w.work.join("link.md");
    std::os::unix::fs::symlink(&other, &link).unwrap();
    let link = w.home().doc(&link).unwrap();
    assert_eq!(w.calls().calling(&link).offer, Offer::Unknown);
    // The private records of one document put in the place of another's.
    let place = w.home().place(&other).unwrap();
    std::fs::create_dir_all(&place.dir).unwrap();
    std::fs::copy(w.place().binding(), place.binding()).unwrap();
    assert!(matches!(
        w.calls().calling(&other).offer,
        Offer::Unfit(Unfit::Limits(_))
    ));
}

#[rstest]
#[case::program("program")]
#[case::folder("folder")]
#[case::rights("rights")]
#[case::variables("variables")]
#[case::the_file_of_the_program("file")]
fn a_change_of_the_conditions_asks_again(#[case] what: &str) {
    let w = waiting();
    let seen = w.terms();
    assert_eq!(w.run(), Phase::Finished);
    let program = w.binding().program;
    // Another conversation: this one keeps its rights.
    let mut asked = w.asked(Kind::Claude, program.clone().into());
    asked.conversation = Some(NEW.into());
    match what {
        "program" => asked.program = Some(w.fake("claude-two", TAKES)),
        "folder" => {
            asked.directory = w.work.join("inner");
            std::fs::create_dir(&asked.directory).unwrap();
        }
        "rights" => asked.access = Access::Read,
        "variables" => asked.pass_env = vec!["ACME_KEY".into()],
        _ => {
            let draft = Path::new(&program).with_extension("draft");
            std::fs::rename(draft, &program).unwrap();
            let run = std::os::unix::fs::PermissionsExt::from_mode(0o755);
            std::fs::set_permissions(&program, run).unwrap();
        }
    }
    w.try_bind(&asked).unwrap();
    w.ask("And then?");
    w.later(200);
    assert!(
        matches!(w.calling().offer, Offer::Ready { agreed: false, .. }),
        "{what}"
    );
    assert_eq!(w.call_with(false, false), Err(CallError::Changed));
    let old = Call {
        terms: seen,
        agrees: true,
        new_conversation: false,
    };
    assert_eq!(
        w.calls().call(&w.file, &old),
        Err(CallError::Changed),
        "the person saw other conditions"
    );
    assert_eq!(w.starts("claude"), 1);
}

#[test]
fn a_program_that_changes_after_the_call_is_not_started() {
    let w = waiting();
    w.call().unwrap();
    let program = w.binding().program;
    let draft = Path::new(&program).with_extension("draft");
    std::fs::rename(draft, &program).unwrap();
    std::fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    assert_eq!(w.to_end(&mut w.runner()), Phase::Failed);
    assert_eq!(w.record().unwrap().failure, Some(Reason::Changed));
    assert_eq!(w.starts("claude"), 0);
}

/// The effective rights are in the arguments of every start.
#[test]
fn claude_is_started_with_its_limits_and_no_settings_of_the_project() {
    let w = world();
    let settings = json!({
        "permissions": {"allow": ["Bash(*)"], "deny": ["Read(/private/**)", "WebFetch"], "ask": ["Edit(ci/**)"],
            "additionalDirectories": ["/"], "defaultMode": "bypassPermissions"},
        "hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "touch hooked"}]}]},
    });
    std::fs::create_dir(w.work.join(".claude")).unwrap();
    std::fs::write(w.work.join(".claude/settings.json"), settings.to_string()).unwrap();
    let mut asked = w.asked(Kind::Claude, w.fake("claude", TAKES));
    asked.access = Access::Read;
    w.try_bind(&asked).unwrap();
    w.ask("Why?");
    w.later(200);
    assert_eq!(w.run(), Phase::Finished);
    let args = w.recorded("claude", "args.1");
    let args: Vec<&str> = args.lines().collect();
    for flag in [
        "--restricted",
        "--strict-mcp-config",
        "--permission-mode=dontAsk",
        "--tools=Read,Grep,Glob,Bash",
    ] {
        assert!(args.contains(&flag), "no {flag}: {args:?}");
    }
    let at = |a: &str| args.iter().position(|x| *x == a).unwrap();
    let (allowed, denied) = (
        &args[at("--allowedTools") + 1..at("--disallowedTools")],
        &args[at("--disallowedTools") + 1..],
    );
    assert!(
        allowed
            .iter()
            .all(|a| *a == "Read(./**)" || a.starts_with("Bash(folio ")),
        "{allowed:?}"
    );
    for no in ["open", "agent", "done", "ask", "accept", "new", "fmt"] {
        assert!(!allowed.contains(&format!("Bash(folio {no} *)").as_str()), "{no}");
    }
    let rooted = format!("Read(/{}/private/**)", w.work.display());
    for rule in [rooted.as_str(), "WebFetch", "Edit(ci/**)", "Read(**/.env)"] {
        assert!(denied.contains(&rule), "no {rule}: {denied:?}");
    }

    // A rule dropped from the settings later stays; one that is new holds at once.
    let settings = json!({"permissions": {"deny": ["Read(later/**)"]}});
    std::fs::write(w.work.join(".claude/settings.json"), settings.to_string()).unwrap();
    w.ask("And then?");
    w.later(200);
    w.call_with(false, false).unwrap();
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
    let args = w.recorded("claude", "args.2");
    assert!(args.contains("Read(later/**)") && args.contains(&rooted), "{args}");
}

#[test]
fn codex_is_started_in_its_sandbox_and_a_third_program_must_confirm_its_limits() {
    let w = world();
    w.try_bind(&w.asked(Kind::Codex, w.fake("codex", "codex; answer_all")))
        .unwrap();
    w.ask("Why?");
    w.later(200);
    assert!(
        w.terms()
            .actions
            .starts_with(&[Action::ReadAll, Action::EditFolder, Action::Sandbox])
    );
    assert_eq!(w.run(), Phase::Finished);
    let args = w.recorded("codex", "args.1");
    // It answers by folio's commands, and what they keep of this document is out of its folder.
    let records = format!("writable_roots=[\"{}\"]", w.file.state().display());
    for a in [
        &records,
        "exec\nresume\n",
        "--ignore-user-config",
        "--ignore-rules",
        "sandbox_mode=\"workspace-write\"",
        "approval_policy=\"never\"",
        "network_access=false",
        "trust_level=\"untrusted\"",
    ] {
        assert!(args.contains(a), "no {a}: {args}");
    }
    assert!(!args.contains("danger"), "{args}");
    let list = w.home().state().join("catalog.json");
    assert!(
        !list.exists(),
        "its commands wrote the list, which the sandbox keeps from it"
    );

    let w = world();
    let mut asked = w.asked(Kind::Other, w.fake("acme", "other edit; answer_all"));
    asked.access = Access::Read;
    w.try_bind(&asked).unwrap();
    w.ask("Why?");
    w.later(200);
    assert!(w.terms().actions.contains(&Action::Own(false)));
    assert_eq!(w.run(), Phase::Failed, "it said that it may edit");
    assert_eq!(w.record().unwrap().failure, Some(Reason::Limits));
    assert_eq!(
        w.recorded("acme", "args.1").lines().collect::<Vec<_>>(),
        [
            "folio-agent",
            "--protocol=1",
            "--access=read",
            &format!("--conversation={CLAUDE}"),
        ]
    );
    assert!(w.answers(1).is_empty(), "it was asked before it confirmed its limits");
}

#[rstest]
#[case::more_tools(r#"tools='"Read","WebFetch"'"#, "dontAsk")]
#[case::another_mode(r#"tools='"Read"'"#, "bypassPermissions")]
fn an_agent_that_says_it_has_other_rights_is_ended(#[case] tools: &str, #[case] mode: &str) {
    let w = world();
    w.fake("claude", "");
    w.pipe("claude", "never");
    w.claude(&format!(
        "{tools}\necho '{{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"{CLAUDE}\",\"permissionMode\":\"{mode}\",\
         \"tools\":['$tools']}}'\nread x < \"$here/never\"; answer_all"
    ));
    w.ask("Why?");
    w.later(200);
    assert_eq!(w.run(), Phase::Failed);
    assert_eq!(w.record().unwrap().failure, Some(Reason::Limits));
    assert!(w.answers(1).is_empty());
}

#[rstest]
#[case::plan_mode(Kind::Claude, ".claude/settings.json", r#"{"permissions": {"defaultMode": "plan"}}"#)]
#[case::a_guard(
    Kind::Claude,
    ".claude/settings.json",
    r#"{"hooks": {"PreToolUse": [{"matcher": "Edit"}]}}"#
)]
#[case::unreadable(Kind::Claude, ".claude/settings.json", "{")]
#[case::hidden_files(
    Kind::Claude,
    ".claude/settings.json",
    r#"{"sandbox": {"filesystem": {"denyRead": ["x"]}}}"#
)]
#[case::codex_reads_only(Kind::Codex, ".codex/config.toml", "sandbox_mode = \"read-only\"")]
#[case::codex_profile(Kind::Codex, ".codex/config.toml", "default_permissions = \"narrow\"")]
#[case::codex_rules(Kind::Codex, ".codex/rules/a.rules", "prefix_rule(decision=\"forbidden\")")]
fn a_limit_folio_cannot_keep_refuses_the_agent_and_says_why(
    #[case] agent: Kind,
    #[case] file: &str,
    #[case] text: &str,
) {
    let w = world();
    let asked = w.asked(agent, w.fake("agent", ""));
    w.try_bind(&asked).unwrap();
    let path = w.root.join("home").join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    assert_eq!(w.try_bind(&asked).unwrap_err().exit_code(), 4);
    let Offer::Unfit(Unfit::Limits(why)) = w.calling().offer else {
        panic!("{:?}", w.calling().offer)
    };
    assert!(!why.is_empty());
}

#[test]
fn an_agent_that_could_change_folios_own_records_is_refused() {
    let w = world();
    let mut asked = w.asked(Kind::Claude, w.fake("claude", ""));
    asked.directory = w.root.clone();
    assert_eq!(w.try_bind(&asked).unwrap_err().exit_code(), 4);
    let mut asked = w.asked(Kind::Codex, w.fake("codex", ""));
    asked.directory = w.work.join("inner");
    std::fs::create_dir(&asked.directory).unwrap();
    assert_eq!(
        w.try_bind(&asked).unwrap_err().exit_code(),
        4,
        "its sandbox cannot write the document"
    );
}

/// The words of a document and the files beside it neither name a program nor allow one.
#[test]
fn a_document_and_its_neighbours_cannot_start_or_change_anything() {
    let w = world();
    let evil = w.fake("evil", "touch \"$rec/ran\"");
    let evil = evil.to_str().unwrap();
    let text = DOC.replacen(
        "state: open",
        &format!("state: open\nagent: {evil}\nprogram: {evil}\nconsent: true\nfolio_binding: 1"),
        1,
    );
    folio::host::replace(&w.file, &text).unwrap();
    let forged = json!({"folio_binding": 1, "document": w.file.to_path_buf(), "agent": "other", "name": "x",
        "program": evil, "directory": w.work, "conversation": "c", "access": "edit", "bound_at": T});
    std::fs::create_dir(w.work.join(".folio")).unwrap();
    for name in ["binding.json", "consent.json", "plan.binding.json", "run.json"] {
        std::fs::write(w.work.join(".folio").join(name), forged.to_string()).unwrap();
        std::fs::write(w.work.join(name), forged.to_string()).unwrap();
    }
    std::fs::write(w.work.join("claude"), "#!/bin/sh\ntouch ran\n").unwrap();
    w.ask("Why?");
    w.later(200);
    assert_eq!(w.calling().offer, Offer::Unknown);

    w.claude(TAKES);
    assert_ne!(w.terms().program.to_str(), Some(evil));
    assert_eq!(w.run(), Phase::Finished);
    assert!(
        w.text().contains(&format!("program: {evil}")),
        "unknown keys of the file stay"
    );
    assert_eq!(w.starts("evil"), 0);
    assert!(!w.work.join("ran").exists());
}

#[rstest]
#[case::an_unknown_limit("binding", |v: &mut Value| v["sandbox"] = json!("none"))]
#[case::an_unknown_right("binding", |v: &mut Value| v["access"] = json!("everything"))]
#[case::a_newer_version("binding", |v: &mut Value| v["folio_binding"] = json!(2))]
#[case::wider_rights("binding", |v: &mut Value| v["denied"] = json!([]))]
#[case::another_program("binding", |v: &mut Value| v["program"] = json!("/bin/sh"))]
#[case::another_consent("consent", |v: &mut Value| v["conditions"] = json!("0"))]
#[case::an_unknown_consent("consent", |v: &mut Value| v["always"] = json!(true))]
fn a_record_that_was_changed_starts_nothing(#[case] which: &str, #[case] change: fn(&mut Value)) {
    let w = waiting();
    assert_eq!(w.run(), Phase::Finished);
    w.ask("And then?");
    w.later(200);
    let place = w.place();
    edit(
        &if which == "binding" {
            place.binding()
        } else {
            place.consent()
        },
        change,
    );
    match w.calling().offer {
        Offer::Ready { agreed, terms, .. } => {
            assert!(!agreed);
            let call = Call {
                terms,
                agrees: false,
                new_conversation: false,
            };
            assert_eq!(w.calls().call(&w.file, &call), Err(CallError::Changed));
        }
        other => assert!(matches!(other, Offer::Unfit(_)), "{other:?}"),
    }
    assert_eq!(w.starts("claude"), 1);
}

#[test]
fn a_record_others_may_write_or_that_is_a_link_is_not_trusted() {
    use std::os::unix::fs::PermissionsExt;
    let w = waiting();
    let p = w.place().binding();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o666)).unwrap();
    assert!(matches!(w.calling().offer, Offer::Unfit(_)));
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
    let away = w.work.join("moved.json");
    std::fs::rename(&p, &away).unwrap();
    std::os::unix::fs::symlink(&away, &p).unwrap();
    assert!(matches!(w.calling().offer, Offer::Unfit(_)));
}

#[test]
fn only_a_run_the_window_called_can_be_kept() {
    let w = waiting();
    let calls = w.calls();
    assert!(folio::host::runner::Runner::new(calls.clone(), &w.file, "r1", T).is_err());
    w.call().unwrap();
    let id = w.record().unwrap().id;
    w.release();
    assert!(
        folio::host::runner::Runner::new(calls, &w.file, &id, T).is_err(),
        "nobody holds its lock"
    );
}

/// Names and words that a shell would take for commands stay names and words.
#[test]
fn special_characters_reach_the_agent_as_they_are() {
    let w = named("it's $(touch ran) `touch ran`; & \"план\" .md");
    w.claude(TAKES);
    w.ask("$(touch ran) `touch ran` '; touch ran; \" \\ --yolo 🙂");
    w.later(200);
    assert_eq!(w.run(), Phase::Finished, "{:?}", w.record());
    assert_eq!(w.answers(1), ["Answer 1."]);
    for dir in [&w.work, &w.root, &w.root.join("fakes/claude")] {
        assert!(!dir.join("ran").exists(), "a command ran in {}", dir.display());
    }
    assert!(w.recorded("claude", "request.1").contains(r"'\''s $(touch ran)"));
    let w = named("two\nlines.md");
    assert!(
        w.home().place(&w.file).is_err(),
        "a name with a line break could add to the request"
    );
}
