//! The person calls the agent of a document: who it is, what it is started with, how it takes
//! the queue, and what the docs say about it. The programs are fakes (`common/calls.rs`).
#![cfg(all(unix, feature = "window"))]

#[path = "agent_call/binding.rs"]
mod binding;
mod common;
#[path = "agent_call/docs.rs"]
mod docs;

use common::calls::*;
use folio::host;
use folio::host::binding::Kind;
use folio::host::call::{Phase, Reason};
use folio::window::FileHost;
use folio_ui::{CallError, Host, Offer};
use rstest::rstest;

#[rstest]
#[case::claude(Kind::Claude, "claude", "claude \"$@\"; answer_all")]
#[case::codex(Kind::Codex, "codex", "codex; answer_all")]
#[case::other(Kind::Other, "acme", "other edit; answer_all")]
fn the_called_agent_goes_on_in_its_conversation_and_takes_everything_that_waits(
    #[case] agent: Kind,
    #[case] name: &str,
    #[case] behaviour: &str,
) {
    let w = world();
    let p = w.fake(name, behaviour);
    w.try_bind(&w.asked(agent, p)).unwrap();
    w.ask("Why no network?");
    w.instruct("Add a test.");
    w.pick();
    w.later(200);
    assert_eq!(w.run(), Phase::Finished, "{:?}", w.record());
    assert_eq!(w.starts(name), 1);
    let args = w.recorded(name, "args.1");
    assert!(args.contains(CLAUDE), "not the exact conversation:\n{args}");
    assert!(!args.contains("--last") && !args.contains("--continue"), "{args}");
    assert_eq!(w.recorded(name, "cwd.1").trim(), w.work.to_str().unwrap());
    let request = w.recorded(name, "request.1");
    assert!(request.contains(w.file.to_str().unwrap()), "{request}");
    for words in ["Why no network?", "Add a test."] {
        assert!(!request.contains(words), "the agent reads the document itself");
    }
    assert!(!w.root.join("fakes").join(name).join("rec/terminal").exists());
    assert_eq!(w.answers(1), ["Answer 1."]);
    assert!(w.text().contains("report.1=\"Done by 1.\""), "{}", w.text());
    assert!(w.status().picks["store"].completed.is_some());
    assert!(w.drained());
}

#[test]
fn starting_and_reading_the_queue_acknowledge_nothing() {
    let w = world();
    w.claude("claude \"$@\"; folio wait \"$doc\" --json > /dev/null");
    w.ask("Why?");
    w.pick();
    w.later(200);
    assert_eq!(w.run(), Phase::Failed);
    let s = w.status();
    assert!(
        s.acked.is_empty() && s.picks.is_empty() && s.working.is_empty(),
        "{s:?}"
    );
    assert!(s.delivered.is_some(), "the agent read it");
    assert_eq!(w.record().unwrap().failure, Some(Reason::Unanswered));
    assert!(!w.drained(), "what waits still waits");
}

#[test]
fn an_unavailable_conversation_needs_its_own_consent_and_the_new_one_is_remembered() {
    let w = world();
    w.claude(
        "case \"$*\" in *--resume=*) echo \"No conversation found with session ID: x\" >&2
         echo '{\"type\":\"result\",\"is_error\":true,\"startup_failure_reason\":\"resume_target_not_found\"}'
         exit 1 ;; esac
         claude \"$@\"; answer_all",
    );
    w.ask("Why?");
    w.later(200);
    assert_eq!(w.run(), Phase::Failed);
    assert_eq!(w.record().unwrap().failure, Some(Reason::Conversation));
    assert!(matches!(
        w.calling().offer,
        Offer::Ready {
            agreed: true,
            conversation: false,
            ..
        }
    ));
    assert_eq!(
        w.call_with(false, false),
        Err(CallError::Changed),
        "nobody allowed a new one"
    );
    assert_eq!(w.starts("claude"), 1);

    w.call_with(false, true).unwrap();
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
    let args = w.recorded("claude", "args.2");
    assert!(!args.contains("--resume") && !args.contains(CLAUDE), "{args}");
    assert_eq!(w.binding().conversation.as_deref(), Some(NEW));
    let rights = |a: String| {
        a.lines()
            .filter(|l| !l.starts_with("--resume"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        rights(args),
        rights(w.recorded("claude", "args.1")),
        "other rights for a new conversation"
    );

    w.ask("And then?");
    w.later(200);
    w.behave("claude", &format!("conversation={NEW}; claude \"$@\"; answer_all"));
    w.call_with(false, false).unwrap();
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
    assert!(w.recorded("claude", "args.3").contains(&format!("--resume={NEW}")));
    assert_eq!(w.answers(2), ["Answer 3."]);
}

#[test]
fn a_new_conversation_that_did_no_work_is_not_kept() {
    let w = world();
    let p = w.fake(
        "claude",
        "claude \"$@\"; echo '{\"type\":\"result\",\"is_error\":true,\"api_error\":\"no_credential\"}'; exit 1",
    );
    let mut asked = w.asked(Kind::Claude, p);
    asked.conversation = None;
    w.try_bind(&asked).unwrap();
    w.ask("Why?");
    w.later(200);
    w.call_with(true, true).unwrap();
    assert_eq!(w.to_end(&mut w.runner()), Phase::Failed);
    assert_eq!(w.record().unwrap().failure, Some(Reason::Login));
    assert_eq!(w.binding().conversation, None);
}

#[test]
fn a_program_that_answers_in_another_conversation_is_ended() {
    let w = world();
    w.claude(&format!("conversation={NEW}; claude \"$@\"; answer_all"));
    w.pipe("claude", "never");
    w.behave(
        "claude",
        &format!("conversation={NEW}; claude \"$@\"; read x < \"$here/never\""),
    );
    w.ask("Why?");
    w.later(200);
    assert_eq!(w.run(), Phase::Failed);
    assert_eq!(w.record().unwrap().failure, Some(Reason::Conversation));
    assert_eq!(w.binding().conversation.as_deref(), Some(CLAUDE));
}

/// A document of an older folio, with keys and words folio does not know.
fn legacy() -> String {
    DOC.replacen(
        "state: open",
        "state: open\nauthor_note: \"kept: yes\"\ntags: [a, b]",
        1,
    ) + "\n<!-- a note -->\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```sh\necho \"## not a heading\"   \n```\n"
}

#[test]
fn an_old_document_with_no_agent_is_not_touched_by_a_look_or_a_binding() {
    let w = world();
    host::replace(&w.file, &legacy()).unwrap();
    let status = w.work.join(".folio/plan.status.json");
    std::fs::create_dir_all(status.parent().unwrap()).unwrap();
    let old = r#"{"watcher":{"since":1,"at":2,"stopped":true},"acked":{"t0001.1":5}}"#;
    std::fs::write(&status, old).unwrap();
    let window = FileHost::new(&w.file).with_calls(Some(w.calls()));
    assert_eq!(window.calling().unwrap().offer, Offer::Unknown);
    assert!(window.snapshot().conflict.is_none());
    assert!(!w.home().path().exists(), "a look alone writes nothing");
    assert!(w.status().owner.is_none(), "a status of before reads as it did");
    w.claude("");
    assert!(matches!(window.calling().unwrap().offer, Offer::Ready { .. }));
    assert_eq!(w.text(), legacy());
    assert_eq!(std::fs::read_to_string(&status).unwrap(), old);
}

#[test]
fn a_call_adds_only_the_answer_to_an_old_document() {
    let w = world();
    host::replace(&w.file, &legacy()).unwrap();
    w.claude("claude \"$@\"; answer_all");
    w.ask("Why?");
    let asked = w.text();
    w.later(200);
    assert_eq!(w.run(), Phase::Finished);
    let after = w.text();
    let mut rest = after.lines();
    for line in asked.lines() {
        assert!(rest.any(|l| l == line), "lost or moved: `{line}`");
    }
    let new: Vec<&str> = after.lines().filter(|l| !asked.lines().any(|a| a == *l)).collect();
    assert!(new.len() <= 2 && new.iter().any(|l| l.contains("Answer 1.")), "{new:?}");
    let doc = host::read(&w.file).unwrap().doc;
    assert_eq!(doc.threads.len(), 1);
}
