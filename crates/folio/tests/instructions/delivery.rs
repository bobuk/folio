//! The queue (SPEC §5): an open instruction reaches the agent through a closed thread, a lost
//! cursor and a restart; reading it completes nothing, and what is over does not come back.

use folio::host::{Reader, status};
use rstest::rstest;

use super::*;

/// Puts every word of the agent about messages at `at`: the clock of the next call is far on.
fn word_at(d: &Doc, at: i64) {
    let path = d.path(".folio/plan.status.json");
    let mut s = json(&std::fs::read_to_string(&path).unwrap());
    for (_, v) in s["acked"].as_object_mut().unwrap() {
        *v = at.into();
    }
    for (_, v) in s["working"].as_object_mut().unwrap() {
        v["at"] = at.into();
    }
    std::fs::write(&path, s.to_string()).unwrap();
}

#[test]
fn an_instruction_is_pending_with_its_kind_context_and_state_until_a_report() {
    let d = doc();
    assert_eq!(
        d.instruct("Say it for trains too."),
        "thread t0001\nmessage t0001.1\ninstruction t0001.1 1 open\n"
    );
    d.ok("answer", &["--to", "t0001.1", "I will."]);
    d.ok("close", &["t0001", "--as", "person"]);
    let p = &d.pending()[0];
    for (key, want) in [
        ("message", "t0001.1"),
        ("thread", "t0001"),
        ("kind", "instruction"),
        ("state", "open"),
        ("block", "goal"),
        ("quote", "no network"),
        ("text", "Say it for trains too."),
        ("block_text", "Notes open with no network."),
    ] {
        assert_eq!(p[key], want, "{key}");
    }
    assert_eq!((&p["activation"], &p["closed"]), (&1.into(), &true.into()));
    assert!(p["version"].is_string());
    let line = d.ok("pending", &[]);
    assert_eq!(
        line,
        "t0001.1 instruction 1 open in goal «no network»: Say it for trains too.\n"
    );
    let r = d.report("t0001.1", 1, "Added trains to the goal.");
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "instruction t0001.1 1 completed\n"),
        "{}",
        r.err
    );
    assert_eq!(d.pending(), json("[]"));
    let again = d.report("t0001.1", 1, "Added trains to the goal.");
    assert_eq!((again.code, again.out.as_str()), (0, ""), "the same report again");
}

#[test]
fn a_new_kind_and_a_withdrawal_are_events_of_their_own() {
    let d = doc();
    d.ok("ask", &["goal", "Trains too?"]);
    d.ok("reply", &["--to", "t0001", "--instruction", "Add trains."]);
    d.ok("kind", &["t0001.1", "instruction"]);
    d.ok("kind", &["t0001.1", "instruction"]);
    d.ok("kind", &["t0001.2", "question"]);
    d.ok("kind", &["t0001.2", "instruction"]);
    let (events, cursor) = d.wait(Some(0));
    assert_eq!(
        events,
        [
            "1 question t0001.1 question - -",
            "2 instruction t0001.2 instruction 1 withdrawn",
            "3 kind_changed t0001.1 instruction 1 open",
            "4 withdrawn t0001.2 question 1 withdrawn",
            "5 kind_changed t0001.2 instruction 2 open",
        ],
        "each event says what its activation is now"
    );
    assert_eq!(cursor, 5);
    let line = d.ok("wait", &["--since", "4", "--timeout", "0"]);
    assert!(line.contains("5 kind_changed t0001.2 2 open: Add trains.\n"), "{line}");
}

#[test]
fn an_open_instruction_comes_again_before_the_cursor_until_the_agent_works_on_it() {
    let d = doc();
    d.instruct("Add trains.");
    d.ok("ask", &["steps", "Why a table?"]);
    d.ok("close", &["t0001", "--as", "person"]);
    let first = [
        "1 instruction t0001.1 instruction 1 open",
        "2 question t0002.1 question - -",
    ];
    assert_eq!(d.wait(None), (first.map(String::from).to_vec(), 3));
    let again = vec!["1 instruction t0001.1 instruction 1 open again".to_string()];
    assert_eq!(d.wait(Some(3)), (again.clone(), 3), "read, but no word of the agent");
    d.ok("working", &["--to", "t0001.1", "--note", "edits the goal"]);
    assert_eq!(d.wait(Some(3)), (vec![], 3), "the agent works on it now");
    word_at(&d, 1_000);
    assert_eq!(d.wait(Some(3)), (again, 3), "no word for long");
    assert_eq!(rows(&d.pending()).len(), 2, "working is no report");
    d.report("t0001.1", 1, "Added trains.");
    assert_eq!(d.wait(Some(3)), (vec![], 3));
    assert_eq!(d.wait(None).0, ["2 question t0002.1 question - -"]);
}

#[test]
fn a_wait_leaves_an_acknowledged_instruction_for_two_minutes() {
    let d = doc();
    d.instruct("Add trains.");
    let file = d.path("plan.md");
    let to = "t0001.1".parse().unwrap();
    folio::host::working(&file, &to, None, 1_000).unwrap();
    let again = |now| Reader::wait(&file, Some(1)).poll(now).unwrap().len();
    assert_eq!(again(1_000 + status::FRESH - 1), 0);
    assert_eq!(again(1_000 + status::FRESH), 1);
}

#[test]
fn a_review_that_starts_again_gives_the_open_instructions_once() {
    let d = doc();
    let mut first = d.review(&[]);
    d.instruct("Add trains.");
    assert_eq!(first.row(), "1 instruction t0001.1 instruction 1 open");
    d.ok("reply", &["--to", "t0001", "--instruction", "And planes."]);
    d.ok("reply", &["--to", "t0001", "--instruction", "And boats."]);
    assert_eq!(first.row(), "2 instruction t0001.2 instruction 1 open");
    assert_eq!(first.row(), "3 instruction t0001.3 instruction 1 open");
    d.ok("working", &["--to", "t0001.1"]);
    first.kill();
    d.report("t0001.2", 1, "Added planes.");
    d.ok("kind", &["t0001.3", "question"]);
    d.ok("close", &["t0001", "--as", "person"]);
    let mut second = d.review(&["--resume", "3"]);
    assert_eq!(
        second.row(),
        "1 instruction t0001.1 instruction 1 open again",
        "acknowledged, not done"
    );
    assert_eq!(second.row(), "4 withdrawn t0001.3 question 1 withdrawn");
    assert_eq!(second.event()["event"], "closed");
    d.ok("ask", &["steps", "--instruction", "Add an index."]);
    assert_eq!(
        second.row(),
        "6 instruction t0002.1 instruction 1 open",
        "nothing twice"
    );
    second.kill();
    // With no cursor: only what still is work.
    let mut third = d.review(&[]);
    assert_eq!(third.row(), "1 instruction t0001.1 instruction 1 open");
    assert_eq!(third.row(), "6 instruction t0002.1 instruction 1 open");
    third.kill();
}

#[test]
fn a_report_on_a_withdrawn_or_given_again_instruction_is_refused() {
    let d = doc();
    d.instruct("Add trains.");
    d.ok("working", &["--to", "t0001.1"]);
    d.ok("kind", &["t0001.1", "question"]);
    let late = d.report("t0001.1", 1, "Added trains.");
    assert_eq!(late.code, 5, "{}", late.err);
    assert!(late.err.contains("activation 1 (withdrawn)"), "{}", late.err);
    assert_eq!(
        rows(&d.pending()),
        ["null - t0001.1 question 1 withdrawn"],
        "a question that waits for an answer"
    );
    d.ok("kind", &["t0001.1", "instruction"]);
    assert_eq!(d.report("t0001.1", 1, "Added trains.").code, 5);
    assert_eq!(
        d.wait(Some(3)).0,
        ["3 kind_changed t0001.1 instruction 2 open again"],
        "the word about the first activation is not about the second"
    );
    assert_eq!(d.report("t0001.1", 2, "Added trains.").code, 0);
    assert_eq!(d.pending(), json("[]"));
}

#[rstest]
#[case::the_agent_takes_back("kind", &["t0001.1", "question", "--as", "agent"], 4)]
#[case::the_agent_instructs("reply", &["--to", "t0001", "--instruction", "x", "--as", "agent"], 4)]
#[case::the_person_reports("report", &["--to", "t0001.1", "--activation", "1", "x", "--as", "person"], 4)]
#[case::no_activation("report", &["--to", "t0001.1", "x"], 2)]
#[case::a_blank_report("report", &["--to", "t0001.1", "--activation", "1", " "], 2)]
#[case::no_such_message("report", &["--to", "t0001.7", "--activation", "1", "x"], 3)]
#[case::no_such_kind("kind", &["t0001.1", "order"], 2)]
fn a_wrong_call_is_refused_with_nothing_written(#[case] command: &str, #[case] args: &[&str], #[case] code: i32) {
    let d = doc();
    d.instruct("Add trains.");
    let before = d.text();
    let r = d.run(command, args);
    assert_eq!(r.code, code, "{}{}", r.out, r.err);
    assert_eq!(d.text(), before);
}

#[test]
fn a_log_older_than_the_kinds_reads_and_keeps_its_cursor() {
    let d = doc_of(&format!("{DOC}{OLD}"));
    std::fs::create_dir(d.path(".folio")).unwrap();
    let old = r#"{"id":1,"event":"question","at":900,"block":"steps","thread":"t0001","message":"t0001.1","text":"Why a table?"}
{"id":2,"event":"reply","at":910,"block":"steps","thread":"t0001","message":"t0001.3","text":"Then name it."}
{"id":3,"event":"reply","at":920,"block":"steps","thread":"t0001","message":"t0001.4","text":"And index it."}
"#;
    std::fs::write(d.path(".folio/plan.events"), old).unwrap();
    assert_eq!(
        d.wait(Some(3)),
        (vec![], 3),
        "a question before the cursor stays there, as before"
    );
    let open = ["2 reply t0001.3 - - -", "3 reply t0001.4 - - -"];
    assert_eq!(d.wait(None), (open.map(String::from).to_vec(), 3));
    d.ok("kind", &["t0001.3", "instruction"]);
    assert_eq!(
        d.wait(Some(3)),
        (vec!["4 kind_changed t0001.3 instruction 1 open".into()], 4)
    );
    let log = std::fs::read_to_string(d.path(".folio/plan.events")).unwrap();
    assert!(log.starts_with(old), "the old lines stay");
}

#[test]
fn a_done_event_older_than_the_instructions_reads() {
    let done = DOC.replace("state: open", "state: done\ndone_at: 900");
    let d = doc_of(&done);
    std::fs::create_dir(d.path(".folio")).unwrap();
    let old = r#"{"id":4,"event":"done","at":900,"result":{"revision":0,"title":null,"state":"done","done_at":900,"tldr":{"decided":"","from_you":null,"risk":null},"blocks":[],"decisions":[],"suggestions":[],"open_threads":[]}}"#;
    std::fs::write(d.path(".folio/plan.events"), format!("{old}\n")).unwrap();
    assert_eq!(d.wait(None), (vec!["4 done - - - -".to_string()], 4), "no second done");
}

#[test]
fn what_the_person_does_in_a_plain_editor_reaches_the_agent_once() {
    let d = doc();
    d.save(&format!("{DOC}\nq> {{#t0001.1 kind=instruction}}\nq> Add an index.\n"));
    let given = "1 instruction t0001.1 instruction 1 open".to_string();
    assert_eq!(d.wait(None), (vec![given.clone()], 1));
    assert_eq!(d.wait(Some(1)).0, [format!("{given} again")], "one event, said again");
    let withdrawn = d.text().replace("kind=instruction", "kind=question state.1=withdrawn");
    d.save(&withdrawn);
    assert_eq!(
        d.wait(Some(1)),
        (vec!["2 withdrawn t0001.1 question 1 withdrawn".into()], 2)
    );
    d.save(&withdrawn.replace(
        "kind=question state.1=withdrawn",
        "kind=instruction state.1=withdrawn state.2=open",
    ));
    assert_eq!(
        d.wait(Some(2)),
        (vec!["3 kind_changed t0001.1 instruction 2 open".into()], 3)
    );
}
