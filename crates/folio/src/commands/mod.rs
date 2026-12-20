//! The commands of the CLI, by kind.

pub mod files;
pub mod ops;
pub mod queue;
pub mod view;

use std::path::Path;

use crate::cli::{Cli, Command, LookArgs};
use crate::host::{self, Result};

/// Runs a command; returns its exit code.
pub fn run(cli: &Cli) -> Result<i32> {
    let now = host::now();
    match &cli.command {
        Command::New {
            file,
            title,
            force,
            body,
        } => {
            let body = body.as_deref().map(ops::text).transpose()?;
            files::new(file, title.as_deref(), *force, body)
        }
        Command::Fmt { file, dry_run, ids } => files::fmt(file, *dry_run, *ids),
        Command::Show { file, json } => view::show(file, *json),
        Command::Check { file } => view::check(file),
        Command::Result { file, json } => view::result(file, *json),
        Command::Pending { file, json } => view::pending(file, *json),
        Command::Wait {
            file,
            since,
            timeout,
            json,
        } => queue::wait(file, *since, *timeout, *json),
        Command::Review {
            file,
            context,
            no_window,
            resume,
            ..
        } => queue::review(file, context.as_deref(), *no_window, *resume),
        Command::Working { file, to, note } => queue::working(file, to, note.as_deref()),
        Command::Open { file, look } => open(file, look),
        Command::Skill => {
            print!("{}", include_str!("../skill.md"));
            Ok(0)
        }
        cmd => {
            let file = file_of(cmd);
            let doc = host::read(file)?.doc;
            let op = ops::op(cmd, &doc, cli.who, now)?.expect("an op command");
            ops::run(file, op, now)
        }
    }
}

fn open(file: &Path, look: &LookArgs) -> Result<i32> {
    host::read(file)?;
    let stop = std::sync::atomic::AtomicBool::new(false);
    crate::open_window(file, false, look, || Ok(0), &stop)
}

fn file_of(cmd: &Command) -> &Path {
    match cmd {
        Command::Ask { file, .. }
        | Command::Reply { file, .. }
        | Command::Answer { file, .. }
        | Command::Suggest { file, .. }
        | Command::Revise { file, .. }
        | Command::Add { file, .. }
        | Command::Pick { file, .. }
        | Command::Accept { file, .. }
        | Command::Reject { file, .. }
        | Command::Close { file, .. }
        | Command::Reopen { file, .. }
        | Command::Done { file } => file,
        _ => Path::new(""),
    }
}
