//! `folio tasks`: the tasks of a finished document. The JSON is the preview the window shows; to
//! print it starts no command and writes nothing. Nothing here creates a task (SPEC §9).

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::Show;
use crate::cli::LookArgs;
use crate::host::tasks::Desk;
use crate::host::tasks::programs::Installed;
use crate::host::{self, HostError, Me, Result};

pub fn tasks(file: &Path, json: bool, look: &LookArgs) -> Result<i32> {
    if json {
        let (out, code) = inspect(file)?;
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
        return Ok(code);
    }
    if Me::from_env().called() {
        let why = "the person makes the tasks, in their window; `folio tasks --json` shows them";
        return Err(HostError::Refused(why.into()));
    }
    host::tasks::finished(file)?;
    crate::open_window(file, Show::Tasks, look)
}

/// The preview as JSON, or why there is none yet, with the exit code.
pub fn inspect(file: &Path) -> Result<(Value, i32)> {
    // It asks no command, so it looks for none.
    let desk = Desk::new(file, Arc::new(Installed::none()));
    match desk.preview() {
        Ok(p) => Ok((serde_json::to_value(p).unwrap_or_default(), 0)),
        Err(e) => {
            let HostError::Unfinished { readiness, .. } = &e else {
                return Err(e);
            };
            eprintln!("folio: {e}");
            let error = json!({"code": "unfinished", "message": e.to_string(), "readiness": readiness});
            Ok((json!({"error": error}), e.exit_code()))
        }
    }
}
