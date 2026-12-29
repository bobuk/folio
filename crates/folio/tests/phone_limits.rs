#![cfg(unix)]
//! The tests of the page never wait for a browser without a limit: a driver that says nothing is
//! ended with its browser, its turn goes to the next test, and the words say who waited for what.
//! The driver here is a shell that says what the test wants, with a process of its own as browser.

#[path = "relay_common/cases.rs"]
mod cases;
#[path = "phone/drive.rs"]
mod drive;

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

use drive::{Drive, Limits, Turns};
use serde_json::{Value, json};

/// No test here waits that long.
const FAR: Duration = Duration::from_secs(60);
const NEAR: Duration = Duration::from_millis(300);
const LIMITS: Limits = Limits {
    start: FAR,
    answer: FAR,
    end: FAR,
};

/// One browser at a time, for one test.
fn turns() -> &'static Turns {
    Box::leak(Box::new(Turns::new(1)))
}

/// Something that ends when the driver and its browser, which hold the other side, have ended.
struct Alive(std::io::PipeReader);

impl Alive {
    fn ends(mut self) {
        let (tell, told) = channel();
        std::thread::spawn(move || tell.send(self.0.read_to_end(&mut Vec::new()).is_ok()));
        assert_eq!(
            told.recv_timeout(FAR / 2),
            Ok(true),
            "the driver or its browser lives on"
        );
    }
}

/// The browser, moment by moment: it starts a process too. Told to end, it takes that with it;
/// killed, it does not. `exit` is for the moment when there is no process to take yet, and a KILL
/// is not lost on one that has only just begun.
const BROWSER: [&str; 3] = ["trap \"kill -KILL \\$!; exit\" TERM", "sleep 600 &", "wait"];

/// A driver that starts a browser and then does `then`.
fn driver(then: &str) -> (Command, Alive) {
    driver_of(&BROWSER, then)
}

fn driver_of(browser: &[&str], then: &str) -> (Command, Alive) {
    let (read, write) = std::io::pipe().unwrap();
    let mut cmd = Command::new("sh");
    let browser = browser.join("\n");
    cmd.args(["-c", &format!("sh -c '{browser}' </dev/null >/dev/null & {then}")]);
    cmd.stderr(write);
    (cmd, Alive(read))
}

const READY: &str = "echo '{\"ready\":\"webkit\"}'; ";

fn started(turns: &'static Turns, then: &str, limits: Limits) -> (Drive, Alive) {
    let (cmd, alive) = driver(&format!("{READY}{then}"));
    let (drive, ready) = Drive::start("webkit", turns.take(), cmd, limits).unwrap();
    assert_eq!(ready["ready"], "webkit");
    (drive, alive)
}

/// The next one gets its turn, though the drive before it is still held.
fn turn_is_free(turns: &'static Turns) {
    let (tell, told) = channel();
    std::thread::spawn(move || {
        drop(turns.take());
        tell.send(())
    });
    assert_eq!(told.recv_timeout(FAR / 2), Ok(()), "the turn was not given back");
}

#[test]
fn a_silent_answer_ends_the_browser_and_names_the_engine_the_person_and_the_act() {
    let turns = turns();
    let limits = Limits { answer: NEAR, ..LIMITS };
    let (mut drive, alive) = started(turns, "cat >/dev/null", limits);
    let why = drive.ask("reader", "press {\"at\":\"done\"}", &json!({})).unwrap_err();
    assert_eq!(why, "webkit reader press {\"at\":\"done\"}: no answer in 300ms");
    assert!(drive.is_over());
    alive.ends();
    turn_is_free(turns);
    // Whoever asks again hears it at once.
    assert_eq!(drive.ask("other", "text", &json!({})), Err(why));
}

#[test]
fn a_silent_start_ends_the_browser_and_gives_the_turn_back() {
    let turns = turns();
    let (cmd, alive) = driver("cat >/dev/null");
    let limits = Limits { start: NEAR, ..LIMITS };
    let why = Drive::start("chromium", turns.take(), cmd, limits).err();
    assert_eq!(why.as_deref(), Some("chromium its start: no answer in 300ms"));
    alive.ends();
    turn_is_free(turns);
}

#[test]
fn a_browser_that_does_not_end_is_ended_and_fails_the_test() {
    let turns = turns();
    let limits = Limits { end: NEAR, ..LIMITS };
    let (mut drive, alive) = started(turns, "read act; echo '{\"ok\":7}'; cat >/dev/null; wait", limits);
    let said = drive.ask("reader", "count", &json!({ "command": "count" }));
    assert_eq!(said, Ok(json!({ "ok": 7 })));
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(drive)));
    let why = failed.unwrap_err().downcast::<String>().unwrap();
    assert_eq!(*why, "webkit the end, after reader count: not in 300ms");
    alive.ends();
    turn_is_free(turns);
}

#[test]
fn a_driver_that_broke_off_or_takes_no_words_holds_nobody() {
    let turns = turns();
    let (mut drive, alive) = started(turns, "read act; kill $!; exit 3", LIMITS);
    let why = drive.ask("reader", "text", &json!({})).unwrap_err();
    assert_eq!(why, "webkit reader text: the browser broke off");
    alive.ends();
    turn_is_free(turns);
    // More than a pipe takes, to one that reads nothing.
    let limits = Limits { answer: NEAR, ..LIMITS };
    let (mut drive, alive) = started(turns, "wait", limits);
    let photo = Value::String("0".repeat(1 << 20));
    let why = drive.ask("reader", "upload", &photo).unwrap_err();
    assert_eq!(why, "webkit reader upload: no answer in 300ms");
    alive.ends();
}

#[test]
fn a_browser_that_ends_when_it_is_told_fails_nothing() {
    let turns = turns();
    let (drive, alive) = started(turns, "read end; test \"$end\" = '\"end\"' && kill $!", LIMITS);
    drop(drive);
    alive.ends();
    turn_is_free(turns);
}

#[test]
fn a_browser_told_to_end_at_any_moment_of_its_start_takes_its_process_with_it() {
    // Before the first of them it has nothing to take. Here it tells itself, so no time matters.
    for at in 1..BROWSER.len() {
        let mut browser = BROWSER.to_vec();
        browser.insert(at, "kill $$");
        let (mut cmd, alive) = driver_of(&browser, "wait");
        let mut driver = cmd.spawn().unwrap();
        // It holds the other side of `alive`.
        drop(cmd);
        alive.ends();
        driver.wait().unwrap();
    }
}

/// Set for the process that [`a_failed_case_says_its_words_while_another_one_hangs`] starts.
const HANGS: &str = "FOLIO_TEST_CASE_HANGS";

fn breaks() {
    // In a thread of its own, as the cases use their browsers.
    std::thread::scope(|s| {
        s.spawn(|| panic!("webkit reader wait: never there"));
    });
}

fn hangs() {
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
}

#[test]
fn a_case_that_hangs_beside_one_that_breaks() {
    if std::env::var_os(HANGS).is_some() {
        cases::cases(&[("the one that hangs", hangs), ("the one that breaks", breaks)]);
    }
}

#[test]
fn a_failed_case_says_its_words_while_another_one_hangs() {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "a_case_that_hangs_beside_one_that_breaks"]);
    cmd.env(HANGS, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut test = cmd.spawn().unwrap();
    let said = BufReader::new(test.stderr.take().unwrap());
    let (tell, told) = channel();
    std::thread::spawn(move || said.lines().map_while(Result::ok).try_for_each(|l| tell.send(l)));
    let mut words = String::new();
    while !words.contains("case the one that breaks: FAILED") {
        let line = told.recv_timeout(FAR / 2);
        words += &line.unwrap_or_else(|e| panic!("{e}, and before it: {words}"));
    }
    assert!(words.contains("webkit reader wait: never there"), "{words}");
    assert_eq!(test.try_wait().unwrap(), None, "the other case still hangs");
    // The end of its input lets it go.
    drop(test.stdin.take());
    assert!(!test.wait().unwrap().success());
}
