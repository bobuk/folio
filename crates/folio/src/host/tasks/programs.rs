//! The commands folio starts to make tasks: `cm` and `gh`, with no shell, their arguments as a
//! list and the words on stdin. A test gives its own [`Commands`], or programs of its own.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::host::binding::{Env, runs, var};

/// How long a command may take. After it nobody knows what the command did.
const MOST: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Cm,
    Gh,
}

impl Program {
    pub fn name(self) -> &'static str {
        match self {
            Program::Cm => "cm",
            Program::Gh => "gh",
        }
    }
}

/// What a command that ended said.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Output {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.code == 0
    }

    /// Why it failed, in its own first words.
    pub fn why(&self) -> String {
        let line = |s: &str| s.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned);
        let said = line(&self.err).or_else(|| line(&self.out));
        said.unwrap_or_else(|| format!("exit code {}", self.code))
    }
}

/// A command with no end that says something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Broken {
    /// It is not on this computer, or did not start: it did nothing.
    Missing,
    /// It was cut off: it may have done its work.
    Cut(String),
}

pub trait Commands: Send + Sync {
    /// Runs the program to its end with `input` on stdin.
    fn run(&self, program: Program, args: &[String], input: &str) -> Result<Output, Broken>;
}

/// The programs of this computer, found once.
pub struct Installed {
    cm: Option<PathBuf>,
    gh: Option<PathBuf>,
    most: Duration,
}

impl Installed {
    /// No command at all: for a look that asks none.
    pub fn none() -> Installed {
        Installed::at(None, None, Duration::ZERO)
    }

    /// By their names in the absolute folders of `PATH`, as an agent's program is found.
    pub fn from_env(env: &Env) -> Installed {
        let path = var(env, "PATH").unwrap_or_default();
        let find = |p: Program| {
            let dirs = std::env::split_paths(&path).filter(|d| d.is_absolute());
            dirs.map(|d| d.join(p.name())).find(|p| runs(p))
        };
        Installed {
            cm: find(Program::Cm),
            gh: find(Program::Gh),
            most: MOST,
        }
    }

    /// These very programs, for tests.
    pub fn at(cm: Option<PathBuf>, gh: Option<PathBuf>, most: Duration) -> Installed {
        Installed { cm, gh, most }
    }
}

type Gathered = (Arc<Mutex<Vec<u8>>>, std::thread::JoinHandle<()>);

/// Reads to the end in a thread of its own; what came so far is there at any time.
fn gather(mut from: impl Read + Send + 'static) -> Gathered {
    let all: Arc<Mutex<Vec<u8>>> = Arc::default();
    let to = all.clone();
    let reading = std::thread::spawn(move || {
        let mut part = [0u8; 8192];
        while let Ok(n) = from.read(&mut part) {
            if n == 0 {
                break;
            }
            to.lock().unwrap_or_else(|p| p.into_inner()).extend(&part[..n]);
        }
    });
    (all, reading)
}

impl Commands for Installed {
    fn run(&self, program: Program, args: &[String], input: &str) -> Result<Output, Broken> {
        let path = match program {
            Program::Cm => &self.cm,
            Program::Gh => &self.gh,
        };
        let mut child = Command::new(path.as_ref().ok_or(Broken::Missing)?)
            .args(args)
            // No question on a terminal, no words about a new version among the answers.
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("NO_COLOR", "1")
            .env_remove("FOLIO_RUN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| Broken::Missing)?;
        if let Some(mut stdin) = child.stdin.take() {
            let input = input.to_owned();
            // A program that reads nothing must not hold folio.
            std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        }
        let out = child.stdout.take().map(gather);
        let err = child.stderr.take().map(gather);
        let end = Instant::now() + self.most;
        let code = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.code(),
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(15)),
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Broken::Cut(format!("no answer in {} s", self.most.as_secs())));
                }
                Err(e) => return Err(Broken::Cut(e.to_string())),
            }
        };
        // Something it left behind may keep the pipe open: do not wait for that.
        let last = Instant::now() + Duration::from_secs(2);
        let words = |of: Option<Gathered>| {
            let Some((all, reading)) = of else {
                return String::new();
            };
            while !reading.is_finished() && Instant::now() < last {
                std::thread::sleep(Duration::from_millis(5));
            }
            let all = all.lock().unwrap_or_else(|p| p.into_inner());
            String::from_utf8_lossy(&all).into_owned()
        };
        let (out, err) = (words(out), words(err));
        match code {
            Some(code) => Ok(Output { code, out, err }),
            None => Err(Broken::Cut("the command was killed".into())),
        }
    }
}

/// `help` names the option `--flag` itself, not a longer one.
pub fn has_flag(help: &str, flag: &str) -> bool {
    help.match_indices(flag).any(|(at, _)| {
        let next = help[at + flag.len()..].chars().next();
        next.is_none_or(|c| !(c.is_alphanumeric() || c == '-'))
    })
}

pub fn args<const N: usize>(all: [&str; N]) -> Vec<String> {
    all.map(str::to_owned).into()
}
