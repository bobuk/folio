//! One run from the call to its end: who may answer meanwhile, a crash, a stop, a closed window,
//! the idle end, Done and each way to fail. Time is the test's clock; the fakes and the test wait
//! for each other on pipes.
#![cfg(all(unix, feature = "window"))]

mod common;

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Barrier};

use common::calls::*;
use folio::host::binding::Kind;
use folio::host::call::{Phase, Reason};
use folio::host::owner::Me;
use folio::host::runner::{GRACE, IDLE, LEAVES, Runner, STALLED};
use folio::host::{self, HostError, Reader};
use folio::window::FileHost;
use folio_ui::{Call, CallError, Host, Offer, Run, Unfit};
use rstest::rstest;
use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};

const TAKES: &str = "claude \"$@\"; answer_all";
/// Says that it is ready, and goes on when the test lets it.
const WAITS: &str = "claude \"$@\"; echo ready > \"$here/ready\"; read x < \"$here/go\"";

/// A question that waited too long, and a fake Claude Code.
fn waiting(behaviour: &str) -> World {
    let w = world();
    w.claude(behaviour);
    w.ask("Why?");
    w.later(200);
    w
}

/// As [`waiting`], with an agent that is at work until [`go`].
fn at_work(then: &str) -> (World, Runner) {
    let w = waiting("");
    w.pipe("claude", "ready");
    w.pipe("claude", "go");
    w.behave("claude", &format!("{WAITS}; {then}"));
    w.call().unwrap();
    let mut r = w.runner();
    w.until(&mut r, |r| r.phase() == Phase::Working);
    ready(&w);
    (w, r)
}

fn ready(w: &World) {
    std::fs::read_to_string(w.root.join("fakes/claude/ready")).unwrap();
}

fn go(w: &World) {
    std::fs::write(w.root.join("fakes/claude/go"), "go\n").unwrap();
}

fn window(w: &World) -> FileHost {
    FileHost::new(&w.file).with_calls(Some(w.calls()))
}

fn taken<T: std::fmt::Debug>(r: host::Result<T>) -> bool {
    matches!(r, Err(HostError::Taken(_)))
}

#[test]
fn of_two_windows_one_starts_the_agent_and_both_show_its_run() {
    let w = waiting(TAKES);
    let call = Call {
        terms: w.terms(),
        agrees: true,
        new_conversation: false,
    };
    let both = Barrier::new(2);
    let results: Vec<_> = std::thread::scope(|s| {
        let calls: Vec<_> = (0..2)
            .map(|_| {
                s.spawn(|| {
                    let host = window(&w);
                    both.wait();
                    host.call_agent(&call)
                })
            })
            .collect();
        calls.into_iter().map(|c| c.join().unwrap()).collect()
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1, "{results:?}");
    assert!(results.contains(&Err(CallError::Answering)));
    assert_eq!(w.held.lock().unwrap().len(), 1);
    for host in [window(&w), window(&w)] {
        assert_eq!(host.calling().unwrap().run, Some(Run::Starting));
    }
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
    assert_eq!(w.answers(1).len(), 1);
}

#[test]
fn a_live_reader_keeps_its_document_and_a_silent_one_loses_it() {
    let w = world();
    w.claude(TAKES);
    let mut reader = Reader::stream(&w.file, None);
    reader.poll(w.now()).unwrap();
    w.ask("Why?");
    reader.poll(w.later(60)).unwrap();
    assert_eq!(w.call(), Err(CallError::Answering), "its agent may still answer");
    assert!(w.consent().is_none() && w.record().is_none());

    // It goes on polling, and its agent says nothing.
    for _ in 0..4 {
        reader.poll(w.later(30)).unwrap();
    }
    w.call().unwrap();
    assert!(taken(reader.poll(w.now())), "two agents would read one queue");
    assert!(taken(Reader::wait(&w.file, None).poll(w.now())));
    assert!(taken(w.answer(&Me::default(), 1, "Late.")));
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
    assert_eq!(w.answers(1), ["Answer 1."]);

    // It answers again once it has read the queue anew, but not what has its answer.
    w.ask("And then?");
    assert!(taken(w.answer(&Me::default(), 2, "Late.")));
    assert!(taken(reader.poll(w.now())), "the old reader is over for good");
    let mut anew = Reader::wait(&w.file, None);
    assert_eq!(anew.poll(w.now()).unwrap().len(), 1);
    assert!(w.answer(&Me::default(), 1, "Another answer.").is_err());
    w.answer(&Me::default(), 2, "Then this.").unwrap();
    assert_eq!((w.answers(1).len(), w.answers(2).len()), (1, 1));
}

#[test]
fn a_review_ends_with_taken_when_the_person_calls_another_agent() {
    let w = world();
    w.claude(TAKES);
    w.clock.store(host::now() - 400, Ordering::SeqCst);
    w.ask("Why?");
    let mut review = Command::new(env!("CARGO_BIN_EXE_folio"))
        .args(["review", "--no-window"])
        .arg(&w.file)
        .env_remove("FOLIO_RUN")
        .envs(&w.env)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(review.stdout.take().unwrap())
        .lines()
        .map(Result::unwrap);
    assert!(lines.next().unwrap().contains("\"question\""));
    w.later(1_000);
    w.call().unwrap();
    let last: serde_json::Value = serde_json::from_str(&lines.last().unwrap()).unwrap();
    assert_eq!(
        (&last["event"], last["cursor"].as_u64()),
        (&"taken".into(), Some(1)),
        "{last}"
    );
    assert_eq!(review.wait().unwrap().code(), Some(4));
}

#[test]
fn a_crash_leaves_the_work_and_the_answers_and_the_next_call_goes_on() {
    let (w, r) = at_work("");
    let id = w.record().unwrap().id;
    let old = Me::of_run(&id);
    w.answer(&old, 1, "Because.").unwrap();
    w.ask("And then?");
    w.crash(r);
    w.later(200);
    let c = w.calling();
    assert_eq!((c.run, c.failure), (None, Some(folio_ui::Failure::Lost)));
    assert!(taken(w.answer(&old, 2, "From the run that is gone.")));

    w.behave("claude", TAKES);
    w.call_with(false, false).unwrap();
    assert!(taken(w.answer(&old, 2, "From the run that is gone.")));
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
    assert_eq!(w.answers(1), ["Because."]);
    assert_eq!(w.answers(2), ["Answer 2."]);
    assert!(w.drained());
}

#[test]
fn an_agent_that_failed_halfway_is_called_again_for_the_rest() {
    let first = "claude \"$@\"; folio answer \"$doc\" --to t0001.1 'First.'; exit 3";
    let w = waiting(first);
    w.ask("And then?");
    let pick = w.pick();
    w.later(200);
    assert_eq!(w.run(), Phase::Failed);
    let r = w.record().unwrap();
    assert_eq!((r.failure, r.code), (Some(Reason::Other), Some(3)));
    assert!(!w.drained());
    w.behave("claude", TAKES);
    w.call_with(false, false).unwrap();
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
    assert_eq!(
        (w.answers(1), w.answers(2)),
        (vec!["First.".into()], vec!["Answer 2.".into()])
    );
    let done = w.status().picks["store"].clone();
    assert!(done.event == pick && done.completed.is_some());
}

#[test]
fn a_stop_ends_the_run_with_everything_it_started_and_nothing_else() {
    let w = waiting("");
    for p in ["ready", "go", "life"] {
        w.pipe("claude", p);
    }
    w.behave(
        "claude",
        "case \"$1\" in bystander) echo here; read x; exit 0 ;; esac
         (read x < \"$here/go\") > \"$here/life\" &
         claude \"$@\"; echo ready > \"$here/ready\"; read x < \"$here/go\"",
    );
    let mut other = Command::new(w.root.join("fakes/claude/claude"))
        .arg("bystander")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(other.stdout.take().unwrap());
    said.read_line(&mut String::new()).unwrap();
    w.call().unwrap();
    let mut r = w.runner();
    w.until(&mut r, |r| r.phase() == Phase::Working);
    let mut life = File::open(w.root.join("fakes/claude/life")).unwrap();
    ready(&w);

    window(&w).stop_agent().unwrap();
    assert_eq!(w.to_end(&mut r), Phase::Stopped);
    assert_eq!(life.read_to_end(&mut Vec::new()).unwrap(), 0, "its child ended with it");
    assert!(other.try_wait().unwrap().is_none(), "another agent was ended");
    drop(other.stdin.take());
    assert!(other.wait().unwrap().success());
    let c = w.calling();
    assert_eq!((c.run, c.failure), (None, None));
    assert!(!w.drained(), "the question still waits");
    w.calls().stop(&w.file).unwrap();
    assert!(!w.place().stop().exists(), "a stop with no run would end the next one");
    w.behave("claude", TAKES);
    w.call_with(false, false).unwrap();
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
}

#[test]
fn an_agent_that_does_not_end_when_asked_is_killed_after_a_grace() {
    let w = waiting("");
    w.pipe("claude", "ready");
    w.pipe("claude", "go");
    w.behave("claude", &format!("trap '' TERM; {WAITS}"));
    w.call().unwrap();
    let mut r = w.runner();
    w.until(&mut r, |r| r.phase() == Phase::Working);
    ready(&w);
    w.calls().stop(&w.file).unwrap();
    r.poll(w.now()).unwrap();
    r.poll(w.later(GRACE - 1)).unwrap();
    assert_eq!(r.phase(), Phase::Stopping);
    assert_eq!(w.calling().run, Some(Run::Stopping));
    w.later(1);
    assert_eq!(w.to_end(&mut r), Phase::Stopped);
}

#[test]
fn closing_the_window_lets_the_answer_finish_and_a_new_window_shows_the_same_run() {
    let (w, mut r) = at_work("answer_all");
    let first = window(&w);
    assert_eq!(first.calling().unwrap().run, Some(Run::Working));
    let id = w.record().unwrap().id;
    drop(first);
    r.poll(w.later(LEAVES * 2)).unwrap();
    assert_eq!(r.phase(), Phase::Working, "the answer is not written yet");
    let again = window(&w);
    assert_eq!(again.calling().unwrap().run, Some(Run::Working));
    assert_eq!(w.record().unwrap().id, id);
    drop(again);
    go(&w);
    assert_eq!(w.to_end(&mut r), Phase::Finished);
    assert_eq!(w.answers(1), ["Answer 1."]);
    assert_eq!(w.starts("claude"), 1);
}

#[test]
fn with_a_window_the_run_takes_new_questions_and_ends_after_two_idle_minutes() {
    let w = waiting(TAKES);
    let host = window(&w);
    assert!(host.calling().is_some());
    w.call().unwrap();
    let mut r = w.runner();
    w.until(&mut r, |r| r.phase() == Phase::Watching);
    r.poll(w.later(IDLE - 1)).unwrap();
    assert_eq!(r.phase(), Phase::Watching);

    w.ask("And then?");
    r.poll(w.now()).unwrap();
    assert_eq!(r.phase(), Phase::Working, "it is started for the new question");
    w.until(&mut r, |r| r.phase() == Phase::Watching);
    assert_eq!(w.answers(2), ["Answer 2."]);
    r.poll(w.later(IDLE - 1)).unwrap();
    assert_eq!(r.phase(), Phase::Watching, "the two minutes begin again");
    r.poll(w.later(1)).unwrap();
    assert_eq!(r.phase(), Phase::Finished);
    assert_eq!(IDLE, 120);
}

#[rstest]
#[case::with_a_window(true, IDLE)]
#[case::with_no_window(false, LEAVES)]
fn an_agent_that_stays_with_nothing_left_is_ended_and_the_run_is_good(#[case] open: bool, #[case] limit: i64) {
    let (w, mut r) = at_work("");
    let _host = open.then(|| {
        let h = window(&w);
        h.calling();
        h
    });
    w.answer(&Me::of_run(&w.record().unwrap().id), 1, "Because.").unwrap();
    r.poll(w.now()).unwrap();
    r.poll(w.later(limit - 1)).unwrap();
    assert_eq!(r.phase(), Phase::Working);
    w.later(1);
    assert_eq!(w.to_end(&mut r), Phase::Finished);
}

#[test]
fn an_agent_that_says_nothing_for_half_an_hour_is_ended_and_its_work_stays() {
    let (w, mut r) = at_work("");
    r.poll(w.later(STALLED - 1)).unwrap();
    assert_eq!(r.phase(), Phase::Working);
    w.later(1);
    assert_eq!(w.to_end(&mut r), Phase::Failed);
    assert_eq!(w.record().unwrap().failure, Some(Reason::Unanswered));
    assert!(!w.drained());
}

#[test]
fn after_done_nothing_is_started_and_the_work_begun_may_end() {
    let (w, mut r) = at_work("exit 0");
    w.done();
    r.poll(w.later(IDLE * 2)).unwrap();
    assert_eq!(r.phase(), Phase::Working, "Done does not cut the agent off");
    go(&w);
    assert_eq!(w.to_end(&mut r), Phase::Finished);
    assert_eq!(w.call_with(false, false), Err(CallError::Answering));
    assert_eq!(w.starts("claude"), 1);

    let w = waiting(TAKES);
    w.call().unwrap();
    w.done();
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
    assert_eq!(w.starts("claude"), 0, "Done came before the start");
}

/// An agent at work in a conversation it began. In the next look, after the document was read, it
/// does `then` and exits, and `after` happens; only then the look goes on to the program.
fn ends_in_a_look(then: &str, after: impl FnOnce(&World) + Send + 'static) -> (Arc<World>, Runner) {
    let w = world();
    let program = w.fake("claude", "");
    w.pipe("claude", "ready");
    w.pipe("claude", "go");
    w.behave("claude", &format!("echo $$ > \"$rec/pid\"; {WAITS}; {then}"));
    let mut asked = w.asked(Kind::Claude, program);
    asked.conversation = None;
    w.try_bind(&asked).unwrap();
    w.ask("Why?");
    w.later(200);
    w.call_with(true, true).unwrap();
    let mut r = w.runner();
    w.until(&mut r, |r| r.phase() == Phase::Working);
    ready(&w);
    let w = Arc::new(w);
    let (world, mut once) = (w.clone(), Some(after));
    let r = r.with_between(Box::new(move || {
        let Some(after) = once.take() else { return };
        go(&world);
        let pid = world.recorded("claude", "pid").trim().parse().unwrap();
        let ended = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
        waitid(WaitId::Pid(Pid::from_raw(pid).unwrap()), ended).unwrap();
        after(&world);
    }));
    (w, r)
}

#[test]
fn an_answer_written_right_before_the_exit_counts() {
    let (w, mut r) = ends_in_a_look("answer_all", |_| {});
    r.poll(w.now()).unwrap();
    assert_eq!(w.answers(1), ["Answer 1."], "all of it came in one look");
    assert_eq!((r.phase(), w.record().unwrap().failure), (Phase::Watching, None));
    assert_eq!(w.to_end(&mut r), Phase::Finished);
    assert_eq!(w.starts("claude"), 1);
}

#[test]
fn a_program_that_fails_right_after_its_answer_keeps_its_conversation() {
    let (w, mut r) = ends_in_a_look("answer_all; exit 3", |_| {});
    r.poll(w.now()).unwrap();
    let run = w.record().unwrap();
    assert_eq!((run.failure, run.code), (Some(Reason::Other), Some(3)));
    assert_eq!(w.binding().conversation.as_deref(), Some(NEW));
}

#[test]
fn done_pressed_right_before_the_exit_finishes_the_run() {
    let (w, mut r) = ends_in_a_look("exit 3", World::done);
    r.poll(w.now()).unwrap();
    assert_eq!((r.phase(), w.record().unwrap().failure), (Phase::Finished, None));
}

#[test]
fn an_exit_with_no_answer_is_unanswered_at_once() {
    let (w, mut r) = ends_in_a_look("exit 0", |_| {});
    r.poll(w.now()).unwrap();
    assert_eq!(r.phase(), Phase::Failed);
    assert_eq!(w.record().unwrap().failure, Some(Reason::Unanswered));
}

/// An editor is half through a save when the program ends.
#[rstest]
#[case::answered("answer_all", Phase::Finished, None, true)]
#[case::answered_and_failed("answer_all; exit 3", Phase::Failed, Some(Reason::Other), true)]
#[case::unanswered("exit 0", Phase::Failed, Some(Reason::Unanswered), true)]
#[case::failed("exit 3", Phase::Failed, Some(Reason::Other), false)]
fn a_document_that_cannot_be_read_at_the_exit_decides_once_it_can(
    #[case] then: &str,
    #[case] phase: Phase,
    #[case] failure: Option<Reason>,
    #[case] keeps: bool,
) {
    let (w, mut r) = ends_in_a_look(then, |w| {
        std::fs::rename(&w.file, w.root.join("whole.md")).unwrap();
        std::fs::write(&w.file, "").unwrap();
    });
    for _ in 0..3 {
        r.poll(w.now()).unwrap();
        assert_eq!(r.phase(), Phase::Working, "nothing is known yet");
        assert_eq!(w.binding().conversation.as_deref(), Some(NEW));
    }
    std::fs::rename(w.root.join("whole.md"), &w.file).unwrap();
    assert_eq!(w.to_end(&mut r), phase);
    assert_eq!(w.record().unwrap().failure, failure);
    assert_eq!(w.binding().conversation.is_some(), keeps);
    assert_eq!(w.starts("claude"), 1, "it is not started again for the same work");
}

#[test]
fn a_document_that_stays_unreadable_ends_the_run_and_keeps_the_conversation() {
    let (w, mut r) = ends_in_a_look("exit 0", |w| std::fs::write(&w.file, "").unwrap());
    r.poll(w.now()).unwrap();
    r.poll(w.later(IDLE - 1)).unwrap();
    assert_eq!(r.phase(), Phase::Working);
    r.poll(w.later(1)).unwrap();
    assert_eq!(r.phase(), Phase::Failed);
    assert_eq!(w.record().unwrap().failure, Some(Reason::Other));
    assert_eq!(w.binding().conversation.as_deref(), Some(NEW));
}

const NO_CREDENTIAL: &str = r#"echo '{"type":"result","is_error":true,"api_error":"no_credential"}'; exit 1"#;
const NO_ROLLOUT: &str = "echo 'Error: no rollout found for thread id x' >&2; exit 1";
const CODEX_401: &str =
    r#"codex; echo '{"type":"turn.failed","error":{"message":"unexpected status 401 Unauthorized"}}'; exit 1"#;
const CODEX_LIMIT: &str =
    r#"codex; echo '{"type":"turn.failed","error":{"message":"You have hit your usage limit."}}'; exit 1"#;

#[rstest]
#[case::claude_login(Kind::Claude, NO_CREDENTIAL, Reason::Login, None)]
#[case::claude_login_words(Kind::Claude, "echo 'Not logged in' >&2; exit 1", Reason::Login, None)]
#[case::claude_quota(
    Kind::Claude,
    r#"echo '{"type":"result","is_error":true,"api_error_status":429}'; exit 1"#,
    Reason::Quota,
    None
)]
#[case::claude_too_old(
    Kind::Claude,
    "echo \"error: unknown option '--restricted'\" >&2; exit 1",
    Reason::Limits,
    None
)]
#[case::codex_login(Kind::Codex, CODEX_401, Reason::Login, None)]
#[case::codex_quota(Kind::Codex, CODEX_LIMIT, Reason::Quota, None)]
#[case::codex_conversation(Kind::Codex, NO_ROLLOUT, Reason::Conversation, None)]
#[case::other_login(Kind::Other, r#"echo '{"error":"login"}'; exit 1"#, Reason::Login, None)]
#[case::other_quota(Kind::Other, r#"echo '{"error":"quota"}'; exit 1"#, Reason::Quota, None)]
#[case::other_conversation(
    Kind::Other,
    r#"echo '{"error":"conversation"}'; exit 1"#,
    Reason::Conversation,
    None
)]
#[case::says_no_limits(Kind::Other, "exit 0", Reason::Limits, None)]
#[case::unknown(Kind::Claude, "claude \"$@\"; exit 7", Reason::Other, Some(7))]
#[case::unanswered(Kind::Claude, "claude \"$@\"; exit 0", Reason::Unanswered, None)]
fn each_failure_has_its_reason_and_can_be_tried_again(
    #[case] agent: Kind,
    #[case] behaviour: &str,
    #[case] reason: Reason,
    #[case] code: Option<i32>,
) {
    let w = world();
    let p = w.fake("agent", behaviour);
    w.try_bind(&w.asked(agent, p)).unwrap();
    w.ask("Why?");
    w.later(200);
    assert_eq!(w.run(), Phase::Failed);
    let r = w.record().unwrap();
    assert_eq!((r.failure, r.code), (Some(reason), code));
    assert!(w.answers(1).is_empty() && !w.drained());

    let good = match agent {
        Kind::Claude => TAKES,
        Kind::Codex => "codex; answer_all",
        Kind::Other => "other edit; answer_all",
    };
    w.behave("agent", good);
    w.call_with(false, reason == Reason::Conversation).unwrap();
    assert_eq!(w.to_end(&mut w.runner()), Phase::Finished);
    assert_eq!(w.answers(1), ["Answer 2."]);
    assert_eq!(w.calling().failure, None);
}

#[test]
fn a_missing_program_is_said_before_the_call_and_after_it() {
    let w = waiting(TAKES);
    let program = w.binding().program;
    w.call().unwrap();
    std::fs::rename(&program, format!("{program}.away")).unwrap();
    assert_eq!(w.to_end(&mut w.runner()), Phase::Failed);
    assert_eq!(w.record().unwrap().failure, Some(Reason::Program));
    let Offer::Unfit(Unfit::Program(p)) = w.calling().offer else {
        panic!("{:?}", w.calling().offer)
    };
    assert_eq!(p, program);
}

/// folio's own process keeps the run: the window that called is gone before the answer is written.
#[test]
fn the_real_process_outlives_its_window_and_a_stop_from_another_one_ends_it() {
    let w = waiting("");
    w.pipe("claude", "ready");
    w.pipe("claude", "go");
    w.behave("claude", &format!("{WAITS}; answer_all"));
    let call = |agrees| {
        let host = FileHost::new(&w.file).with_calls(Some(w.real_calls()));
        let call = Call {
            terms: w.terms(),
            agrees,
            new_conversation: false,
        };
        host.call_agent(&call).unwrap();
    };
    // Whoever gets the lock of the run knows that its process is gone.
    let over = || w.place().open(&w.place().run_lock()).unwrap().lock().unwrap();
    call(true);
    ready(&w);
    assert!(matches!(w.calling().run, Some(Run::Starting | Run::Working)));
    go(&w);
    over();
    assert_eq!(w.record().unwrap().phase, Phase::Finished);
    assert_eq!(w.answers(1), ["Answer 1."]);
    assert!(!w.root.join("fakes/claude/rec/terminal").exists());

    w.ask("And then?");
    call(false);
    ready(&w);
    w.real_calls().stop(&w.file).unwrap();
    over();
    assert_eq!(w.record().unwrap().phase, Phase::Stopped);
    assert!(w.answers(2).is_empty());
}
