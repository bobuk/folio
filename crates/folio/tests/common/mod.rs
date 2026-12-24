//! Running the binary in a test's own folder.
#![allow(dead_code)]

#[cfg(all(unix, feature = "window"))]
pub mod calls;
#[cfg(feature = "window")]
pub mod window;

pub mod notes;

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

pub struct Run {
    pub code: i32,
    pub out: String,
    pub err: String,
}

pub fn folio(dir: &Path, args: &[&str], stdin: Option<&str>) -> Run {
    folio_env(dir, args, stdin, &[])
}

/// As [`folio`], with environment variables set (`Some`) or removed (`None`) on the child only.
pub fn folio_env(dir: &Path, args: &[&str], stdin: Option<&str>, env: &[(&str, Option<&Path>)]) -> Run {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_folio"));
    for (k, v) in env {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
    let mut child = cmd
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(s) = stdin {
        child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
    }
    drop(child.stdin.take());
    let o = child.wait_with_output().unwrap();
    Run {
        code: o.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}
