//! Running the binary in a test's own folder, with a home of its own.
#![allow(dead_code)]

#[cfg(all(unix, feature = "window"))]
pub mod calls;
#[cfg(feature = "window")]
pub mod window;

pub mod notes;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use folio::host::home::Platform;
use folio::host::{DocFile, Home};

/// The name of a sandbox's home folder, beside the folder to work in.
const HOME: &str = "folio-home";

/// A test's own computer: a folder to work in, and beside it an empty home.
pub struct Sandbox {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

pub fn sandbox() -> Sandbox {
    let tmp = tempfile::tempdir().unwrap();
    // With links resolved (/private/var on macOS), as folio prints it.
    let root = tmp.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("work")).unwrap();
    std::fs::create_dir(root.join(HOME)).unwrap();
    Sandbox { _tmp: tmp, root }
}

impl Sandbox {
    /// The folder to work in.
    pub fn path(&self) -> PathBuf {
        self.root.join("work")
    }

    /// The person's home folder.
    pub fn home_dir(&self) -> PathBuf {
        self.root.join(HOME)
    }

    pub fn home(&self) -> Home {
        Home::new(&self.home_dir(), None, Platform::HERE).unwrap()
    }

    /// A file of the folder to work in as a document.
    pub fn doc(&self, file: &str) -> DocFile {
        self.home().doc(&self.path().join(file)).unwrap()
    }
}

/// Makes `root` a git repository, as far as folio looks.
pub fn git(root: &Path) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
}

pub struct Run {
    pub code: i32,
    pub out: String,
    pub err: String,
}

pub fn folio(dir: &Path, args: &[&str], stdin: Option<&str>) -> Run {
    folio_env(dir, args, stdin, &[])
}

/// The home of the [`Sandbox`] that `dir` is in.
pub fn home_of(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().map(|d| d.join(HOME)).find(|h| h.is_dir())
}

/// folio in `dir`, a folder of a [`Sandbox`], with the home of that.
pub fn command(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_folio"));
    // Never the home of whoever runs the tests.
    cmd.env("HOME", home_of(dir).unwrap_or_else(|| "/nowhere".into()));
    // Nor their agent: the conversation that runs the tests and its skills.
    let theirs = ["CLAUDE_CONFIG_DIR", "CLAUDE_CODE_SESSION_ID", "CODEX_THREAD_ID"];
    for k in ["XDG_STATE_HOME", "XDG_CONFIG_HOME"].into_iter().chain(theirs) {
        cmd.env_remove(k);
    }
    cmd.current_dir(dir);
    cmd
}

/// As [`folio`], with environment variables set (`Some`) or removed (`None`) on the child only.
pub fn folio_env(dir: &Path, args: &[&str], stdin: Option<&str>, env: &[(&str, Option<&Path>)]) -> Run {
    let mut cmd = command(dir);
    for (k, v) in env {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
    let mut child = cmd
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(s) = stdin {
        // A command that refuses before it reads closes the pipe.
        let _ = child.stdin.take().unwrap().write_all(s.as_bytes());
    }
    drop(child.stdin.take());
    let o = child.wait_with_output().unwrap();
    Run {
        code: o.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

/// Every file and folder under `dir` with its contents, by its path from there.
pub fn tree(dir: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for p in std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().path()) {
            let name = p.strip_prefix(dir).unwrap().to_string_lossy().into_owned();
            if p.is_dir() {
                out.push((name, None));
                todo.push(p);
            } else {
                out.push((name, Some(std::fs::read(&p).unwrap())));
            }
        }
    }
    out.sort();
    out
}

/// The names of [`tree`].
pub fn names(dir: &Path) -> Vec<String> {
    tree(dir).into_iter().map(|(n, _)| n).collect()
}
