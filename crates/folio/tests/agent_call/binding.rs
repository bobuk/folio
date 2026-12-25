//! `folio agent bind`: what is remembered, where, and what is refused.

use folio::host::HostError;
use folio::host::binding::{self, Access};
use folio::host::owner::Me;

use super::*;
use crate::common::{Run, folio_env};

fn cli(w: &World, args: &[&str]) -> Run {
    let home = w.root.join("home");
    let env = [
        ("HOME", Some(home.as_path())),
        ("XDG_STATE_HOME", None),
        ("CLAUDE_CONFIG_DIR", None),
        ("CODEX_HOME", None),
        ("FOLIO_RUN", None),
        ("CLAUDE_CODE_SESSION_ID", None),
        ("CODEX_THREAD_ID", None),
    ];
    folio_env(&w.work, args, None, &env)
}

/// `folio wait` as the conversation that the variables `ids` name runs it. The programs of the
/// agents are fakes in a folder of `PATH`.
fn heard(w: &World, ids: &[(&str, &str)]) -> Option<folio::host::binding::Binding> {
    let home = w.root.join("home");
    let claude = w.fake("claude", "");
    let codex = w.fake("codex", "");
    let bins = [
        claude.parent().unwrap(),
        codex.parent().unwrap(),
        std::path::Path::new("/usr/bin"),
    ];
    let path = std::path::PathBuf::from(std::env::join_paths(bins).unwrap());
    let id = |name| {
        ids.iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| std::path::Path::new(*v))
    };
    let env = [
        ("HOME", Some(home.as_path())),
        ("PATH", Some(path.as_path())),
        ("XDG_STATE_HOME", None),
        ("CLAUDE_CONFIG_DIR", None),
        ("CODEX_HOME", None),
        ("FOLIO_RUN", None),
        ("CLAUDE_CODE_SESSION_ID", id("CLAUDE_CODE_SESSION_ID")),
        ("CODEX_THREAD_ID", id("CODEX_THREAD_ID")),
    ];
    let r = folio_env(&w.work, &["wait", "plan.md", "--timeout", "0", "--json"], None, &env);
    assert_eq!(r.code, 0, "{}", r.err);
    w.place().read(&w.place().binding()).unwrap()
}

#[test]
fn a_conversation_that_listens_is_bound_by_itself() {
    let w = world();
    assert!(heard(&w, &[]).is_none(), "nobody says who runs it");
    let both = [("CLAUDE_CODE_SESSION_ID", CLAUDE), ("CODEX_THREAD_ID", NEW)];
    assert!(heard(&w, &both).is_none(), "two say it");
    assert!(heard(&w, &[("CLAUDE_CODE_SESSION_ID", "the last one")]).is_none());
    // The conversation began in another folder than the one folio runs in.
    let began = w.root.join("began");
    let kept = w.root.join("home/.claude/projects/-began");
    std::fs::create_dir_all(&began).unwrap();
    std::fs::create_dir_all(&kept).unwrap();
    let line = serde_json::json!({ "type": "user", "cwd": began });
    let text = format!("{{\"type\":\"mode\"}}\n{line}\n");
    std::fs::write(kept.join(format!("{CLAUDE}.jsonl")), text).unwrap();
    let b = heard(&w, &[("CLAUDE_CODE_SESSION_ID", CLAUDE)]).unwrap();
    assert_eq!((b.conversation.as_deref(), b.access), (Some(CLAUDE), Access::Read));
    assert_eq!(b.directory, began.to_str().unwrap());
    assert!(w.consent().is_none(), "the person is still asked");
    // The next conversation that works with the document takes its place.
    let b = heard(&w, &[("CODEX_THREAD_ID", NEW)]).unwrap();
    assert_eq!((b.name.as_str(), b.conversation.as_deref()), ("Codex", Some(NEW)));
    assert_eq!(b.access, Access::Edit, "its read-only sandbox cannot write an answer");
    assert!(w.consent().is_none());
}

#[test]
fn a_binding_that_an_agent_asked_for_stays() {
    let w = world();
    let p = w.fake("claude", "");
    w.try_bind(&w.asked(folio::host::binding::Kind::Claude, p)).unwrap();
    let asked = w.binding();
    assert_eq!(heard(&w, &[("CODEX_THREAD_ID", NEW)]), Some(asked));
}

#[rstest::rstest]
#[case::edit(&["--access", "edit"], Access::Edit, &[])]
#[case::a_variable(&["--access", "read", "--pass-env", "ACME_KEY"], Access::Read, &["ACME_KEY"])]
fn a_conversation_bound_by_itself_may_ask_for_its_own_rights_once(
    #[case] rights: &[&str],
    #[case] access: Access,
    #[case] pass_env: &[&str],
) {
    let w = world();
    let ids = [("CLAUDE_CODE_SESSION_ID", CLAUDE)];
    assert!(heard(&w, &ids).unwrap().by_itself);
    let p = w.fake("claude", "");
    let bind = |rights: &[&str]| {
        let who = ["agent", "bind", "plan.md", "claude", "--conversation", CLAUDE];
        cli(&w, &[&who[..], &["--program", p.to_str().unwrap()], rights].concat())
    };
    let r = bind(rights);
    assert_eq!(r.code, 0, "{}", r.err);
    let asked = w.binding();
    assert_eq!((asked.access, asked.by_itself), (access, false));
    assert_eq!(asked.pass_env, pass_env);
    assert!(w.consent().is_none(), "the person is still asked");
    assert_eq!(heard(&w, &ids), Some(asked), "listening again changes nothing");
    // What the agent asked for is its limit from now on.
    let more = ["--access", "edit", "--pass-env", "ACME_KEY", "--pass-env", "MORE"];
    assert_eq!(bind(&more).code, 4);
}

#[test]
fn an_old_skill_of_the_user_is_written_again_and_a_changed_one_stays() {
    let w = world();
    let file = w.root.join("home/.agents/skills/folio/SKILL.md");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let old = include_str!("../fixtures/skill-old.md");
    std::fs::write(&file, old).unwrap();
    heard(&w, &[]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), folio::agent::SKILL);
    std::fs::write(&file, format!("{old}mine\n")).unwrap();
    heard(&w, &[]);
    assert!(std::fs::read_to_string(&file).unwrap().ends_with("mine\n"));
}

#[test]
fn the_command_binds_the_exact_conversation_for_the_user_alone() {
    use std::os::unix::fs::PermissionsExt;
    let w = world();
    let before = w.text();
    let p = w.fake("claude", "");
    let program = p.to_str().unwrap();
    let args = [
        "agent",
        "bind",
        "plan.md",
        "claude",
        "--access",
        "read",
        "--program",
        program,
    ];
    let r = cli(
        &w,
        &[&args[..], &["--conversation", CLAUDE, "--deny", "Read(private/**)"]].concat(),
    );
    assert_eq!((r.code, r.out.as_str()), (0, "bound Claude Code\n"), "{}", r.err);
    let b = w.binding();
    assert_eq!(
        (b.program.as_str(), b.directory.as_str()),
        (program, w.work.to_str().unwrap())
    );
    assert_eq!((b.conversation.as_deref(), b.access), (Some(CLAUDE), Access::Read));
    assert!(b.denied.contains(&"Read(private/**)".to_string()));
    assert_eq!(w.text(), before, "the document knows nothing of it");
    assert!(
        !w.persisted()
            .iter()
            .any(|(p, t)| p.starts_with(&w.work) && t.contains(CLAUDE))
    );
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&w.place().dir), mode(&w.place().binding())), (0o700, 0o600));
    assert!(w.consent().is_none(), "binding allows nothing");

    let shown = cli(&w, &["agent", "binding", "plan.md"]).out;
    assert!(
        shown.contains(&format!("conversation {CLAUDE}\naccess read\n")),
        "{shown}"
    );
    let json: serde_json::Value =
        serde_json::from_str(&cli(&w, &["agent", "binding", "plan.md", "--json"]).out).unwrap();
    assert_eq!(json["agent"], "claude");
    assert_eq!(cli(&w, &["agent", "unbind", "plan.md"]).out, "unbound\n");
    assert_eq!(cli(&w, &["agent", "binding", "plan.md"]).code, 3);
}

#[test]
fn a_wrong_or_unknown_limit_is_refused_with_its_exit_code() {
    let w = world();
    let p = w.fake("claude", "");
    let program = p.to_str().unwrap();
    let bind = |more: &[&str]| {
        cli(
            &w,
            &[&["agent", "bind", "plan.md"], more, &["--program", program]].concat(),
        )
    };
    for (args, code) in [
        (vec!["claude", "--conversation", CLAUDE], 2),
        (vec!["claude", "--access", "all"], 2),
        (vec!["claude", "--access", "read", "--conversation", "the last one"], 2),
        (vec!["claude", "--access", "read", "--conversation", ""], 2),
        (vec!["other", "--access", "read"], 2),
        (vec!["claude", "--access", "read", "--deny", "Bash"], 4),
        (vec!["claude", "--access", "read", "--deny", "not a rule"], 4),
        (vec!["codex", "--access", "read"], 4),
        (vec!["codex", "--access", "edit", "--deny", "Read(x)"], 4),
        (
            vec!["other", "--name", "Acme", "--access", "read", "--deny", "Read(x)"],
            4,
        ),
        (vec!["claude", "--access", "read", "--pass-env", "A=B"], 4),
    ] {
        let r = bind(&args);
        assert_eq!(r.code, code, "{args:?}: {}", r.err);
    }
    assert_eq!(
        cli(&w, &["agent", "bind", "none.md", "claude", "--access", "read"]).code,
        3
    );
    assert!(!w.place().binding().exists());
}

#[test]
fn a_program_is_found_only_in_an_absolute_folder_of_path() {
    let w = world();
    let p = w.fake("claude", "");
    let mut near = world();
    near.fake("claude", "");
    let mut asked = near.asked(Kind::Claude, p.clone());
    asked.program = None;
    near.env
        .insert("PATH".into(), format!(".:bin:{}", p.parent().unwrap().display()).into());
    assert_eq!(near.try_bind(&asked).unwrap().program, p.to_str().unwrap());
    near.env.insert("PATH".into(), ".:bin".into());
    assert!(matches!(near.try_bind(&asked), Err(HostError::NotFound(_))));
}

#[test]
fn the_same_conversation_or_one_with_no_id_never_gets_more_rights() {
    let w = world();
    let p = w.fake("claude", "");
    let mut asked = w.asked(Kind::Claude, p);
    asked.access = Access::Read;
    asked.denied = vec!["Read(private/**)".into()];
    w.try_bind(&asked).unwrap();
    let mut wider = asked.clone();
    wider.access = Access::Edit;
    assert!(matches!(w.try_bind(&wider), Err(HostError::Refused(_))));
    wider.conversation = None;
    assert!(
        matches!(w.try_bind(&wider), Err(HostError::Refused(_))),
        "a new conversation too"
    );
    let mut fewer = asked.clone();
    fewer.denied.clear();
    assert!(
        matches!(w.try_bind(&fewer), Err(HostError::Refused(_))),
        "a rule was dropped"
    );
    let mut more = asked.clone();
    more.pass_env = vec!["ACME_KEY".into()];
    assert!(
        matches!(w.try_bind(&more), Err(HostError::Refused(_))),
        "a variable was added"
    );
    assert_eq!(w.binding().access, Access::Read);
    let mut another = wider.clone();
    another.conversation = Some(NEW.into());
    assert_eq!(
        w.try_bind(&another).unwrap().access,
        Access::Edit,
        "the person is asked about it"
    );
}

/// The order of a race: `folio agent bind` ends after folio looked who is bound and before folio
/// keeps the binding it made itself.
#[test]
fn a_binding_made_by_itself_never_replaces_one_that_was_asked_for() {
    let w = world();
    let p = w.fake("claude", "");
    let asked = binding::make(&w.file, &w.asked(Kind::Claude, p), &w.env, w.now()).unwrap();
    let mut same = asked.clone();
    same.by_itself = true;
    same.access = Access::Read;
    let mut another = same.clone();
    another.conversation = Some(NEW.into());
    let bind = |b| binding::bind(&w.file, b, &Me::default()).unwrap();
    // One that folio made gives its place to the next one, and to one that is asked for.
    for b in [&same, &another, &asked] {
        bind(b);
        assert_eq!(&w.binding(), b);
    }
    let kept = std::fs::read(w.place().binding()).unwrap();
    for b in [&same, &another] {
        bind(b);
        assert_eq!(std::fs::read(w.place().binding()).unwrap(), kept);
    }
}

#[test]
fn a_called_agent_binds_nobody_and_a_live_run_keeps_its_binding() {
    let w = world();
    w.claude("claude \"$@\"; answer_all");
    let b = w.binding();
    let r = folio::host::binding::bind(&w.file, &b, &Me::of_run("r1"));
    assert!(matches!(r, Err(HostError::Refused(_))));
    w.ask("Why?");
    w.later(200);
    w.call().unwrap();
    assert!(matches!(
        w.try_bind(&w.asked(Kind::Claude, b.program.into())),
        Err(HostError::Refused(_))
    ));
    assert!(folio::host::binding::unbind(&w.file, &Me::default()).is_err());
}
