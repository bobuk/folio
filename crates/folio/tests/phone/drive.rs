//! The process that drives a browser, and the way to it. No wait for it is without a limit: one
//! that says nothing is ended with its browser, its turn goes to the next, and the test fails with
//! what it waited for.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};
use serde_json::Value;

/// How many browsers run at once. A test holds one at a time, so nobody waits for themselves.
pub struct Turns {
    most: usize,
    running: Mutex<usize>,
    free: Condvar,
}

impl Turns {
    pub const fn new(most: usize) -> Turns {
        Turns {
            most,
            running: Mutex::new(0),
            free: Condvar::new(),
        }
    }

    pub fn take(&'static self) -> Turn {
        let running = self.running.lock().unwrap();
        *self.free.wait_while(running, |n| *n >= self.most).unwrap() += 1;
        Turn(self)
    }
}

pub struct Turn(&'static Turns);

impl Drop for Turn {
    fn drop(&mut self) {
        *self.0.running.lock().unwrap() -= 1;
        self.0.free.notify_one();
    }
}

/// How long the driver may take. Its own limits (`drive.mjs`) are shorter and say more, so these
/// pass only when it, or its browser, hangs.
#[derive(Clone, Copy)]
pub struct Limits {
    pub start: Duration,
    pub answer: Duration,
    pub end: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            start: Duration::from_secs(60),
            answer: Duration::from_secs(90),
            end: Duration::from_secs(30),
        }
    }
}

pub struct Drive {
    engine: &'static str,
    limits: Limits,
    turn: Option<Turn>,
    process: Child,
    /// Threads write and read, so a full pipe holds no test.
    to: Sender<String>,
    from: Receiver<String>,
    /// Who did what last.
    last: String,
    /// Why nobody answers any more.
    over: Option<String>,
}

impl Drive {
    /// Starts `cmd`; its first line says that it is ready.
    pub fn start(engine: &'static str, turn: Turn, mut cmd: Command, limits: Limits) -> Result<(Drive, Value), String> {
        let mut process = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut stdin = process.stdin.take().unwrap();
        let stdout = BufReader::new(process.stdout.take().unwrap());
        let (to, lines) = channel::<String>();
        std::thread::spawn(move || lines.iter().try_for_each(|line| writeln!(stdin, "{line}")));
        let (tell, from) = channel();
        std::thread::spawn(move || {
            let mut lines = stdout.lines().map_while(Result::ok);
            lines.try_for_each(|line| tell.send(line))
        });
        let mut drive = Drive {
            engine,
            limits,
            turn: Some(turn),
            process,
            to,
            from,
            last: "its start".into(),
            over: None,
        };
        let ready = drive.hear(limits.start)?;
        Ok((drive, ready))
    }

    /// The answer to `line`, which is the act `act` of the person `who`.
    pub fn ask(&mut self, who: &str, act: &str, line: &Value) -> Result<Value, String> {
        if let Some(over) = &self.over {
            return Err(over.clone());
        }
        // A photo is long.
        self.last = format!("{who} {}", act.chars().take(300).collect::<String>());
        // When it cannot be sent there is no answer either.
        let _ = self.to.send(line.to_string());
        self.hear(self.limits.answer)
    }

    /// It was ended, or ended by itself, before the test was over.
    pub fn is_over(&self) -> bool {
        self.over.is_some()
    }

    fn hear(&mut self, limit: Duration) -> Result<Value, String> {
        let why = match self.from.recv_timeout(limit) {
            Ok(line) => match serde_json::from_str(&line) {
                Ok(said) => return Ok(said),
                Err(e) => format!("{e}: {line:?}"),
            },
            Err(RecvTimeoutError::Timeout) => format!("no answer in {limit:?}"),
            Err(RecvTimeoutError::Disconnected) => "the browser broke off".into(),
        };
        Err(self.give_up(&why))
    }

    fn give_up(&mut self, why: &str) -> String {
        end(&mut self.process);
        self.turn = None;
        let over = format!("{} {}: {why}", self.engine, self.last);
        self.over = Some(over.clone());
        over
    }

    /// Its output ends with it.
    fn ended(&self) -> bool {
        let begun = Instant::now();
        loop {
            match self.from.recv_timeout(self.limits.end.saturating_sub(begun.elapsed())) {
                Ok(_) => {}
                Err(e) => return e == RecvTimeoutError::Disconnected,
            }
        }
    }
}

impl Drop for Drive {
    fn drop(&mut self) {
        if self.is_over() {
            return;
        }
        // The driver closes its browser and goes.
        let _ = self.to.send("\"end\"".into());
        if self.ended() {
            let _ = self.process.kill();
            let _ = self.process.wait();
            return;
        }
        self.last = format!("the end, after {}", self.last);
        let why = self.give_up(&format!("not in {:?}", self.limits.end));
        if !std::thread::panicking() {
            panic!("{why}");
        }
        // The test fails for another reason; this may be the same one.
        let _ = writeln!(std::io::stderr(), "{why}");
    }
}

/// Ends the process and all that it started: a browser has a group of its own, and outlives a
/// driver that is killed.
fn end(process: &mut Child) {
    let id = process.id();
    // So it starts nothing more.
    signal(id, Signal::STOP);
    for one in started_by(id) {
        signal(one, Signal::KILL);
    }
    let _ = process.kill();
    let _ = process.wait();
}

fn signal(id: u32, signal: Signal) {
    if let Some(id) = Pid::from_raw(id as i32) {
        let _ = kill_process(id, signal);
    }
}

fn started_by(id: u32) -> Vec<u32> {
    let listed = Command::new("ps").args(["-A", "-o", "pid=", "-o", "ppid="]).output();
    let listed = listed.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let all: Vec<(u32, u32)> = listed
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut ids = l.split_whitespace().map(|n| n.parse().ok());
            Some((ids.next()??, ids.next()??))
        })
        .collect();
    let mut found = vec![id];
    let mut next = 0;
    while next < found.len() {
        let of = found[next];
        found.extend(all.iter().filter(|(_, parent)| *parent == of).map(|(one, _)| *one));
        next += 1;
    }
    found.split_off(1)
}
