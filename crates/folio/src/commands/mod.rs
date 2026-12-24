//! The commands of the CLI, by kind.

pub mod files;
pub mod ops;
pub mod parts;
pub mod queue;
pub mod tasks;
pub mod view;

use std::path::Path;

use clap::CommandFactory;

use crate::Show;
use crate::agent::{self as skill, Places};
use crate::cli::{AgentAction, BindArgs, Cli, Command, LookArgs};
use crate::host::binding::{self, Binding, Env, Home};
use crate::host::picks::Said;
use crate::host::{self, HostError, Me, Result};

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
        Command::Working {
            file,
            to,
            block,
            event,
            rewrite,
            complete,
            note,
        } => {
            let note = note.as_deref();
            match (to, block, event) {
                (Some(to), ..) => queue::working(file, to, note),
                (None, Some(block), Some(event)) => {
                    let said = Said {
                        rewrite,
                        note,
                        complete: *complete,
                    };
                    host::picks::working_as(&Me::from_env(), file, block, *event, &said, now)?;
                    Ok(0)
                }
                _ => Err(host::HostError::Usage("give --to MSG, or --block ID --event N".into())),
            }
        }
        Command::Open { file, look, review } => open(file, look, *review),
        Command::Tasks { file, json, look } => tasks::tasks(file, *json, look),
        Command::Skill => {
            print!("{}", crate::agent::SKILL);
            Ok(0)
        }
        Command::Agent { action } => agent(action),
        Command::Completions { shell } => {
            clap_complete::generate(*shell, &mut Cli::command(), "folio", &mut std::io::stdout());
            Ok(0)
        }
        cmd => {
            let file = file_of(cmd);
            let doc = host::read(file)?.doc;
            let op = ops::op(cmd, &doc, cli.who, now)?.expect("an op command");
            ops::run(file, op, &ops::because(cmd)?, now)
        }
    }
}

fn agent(action: &AgentAction) -> Result<i32> {
    let places = Places::from_env()?;
    let (report, a) = match action {
        AgentAction::Install(a) => (skill::install(&places, a.agent, a.global)?, a),
        AgentAction::Uninstall(a) => (skill::uninstall(&places, a.agent, a.global)?, a),
        AgentAction::Bind(a) => return bind(a),
        AgentAction::Unbind { file } => {
            host::read(file)?;
            let was = binding::unbind(file, &home()?.0, &Me::from_env())?;
            println!("{}", if was { "unbound" } else { "no agent" });
            return Ok(0);
        }
        AgentAction::Binding { file, json } => return show_binding(file, *json),
        AgentAction::Serve { run, file } => return serve(file, run),
    };
    if a.json {
        println!("{}", serde_json::to_string(&report).unwrap_or_default());
        return Ok(0);
    }
    let path = report.path.display();
    match (report.written, report.kept) {
        (Some(true), _) => println!("installed {path}"),
        (Some(false), _) => println!("up to date {path}"),
        (None, None) => println!("removed {}", report.path.parent().unwrap_or(&report.path).display()),
        (None, Some("not_folio")) => println!("kept {path}: not folio's skill"),
        (None, Some(_)) => println!("no skill at {path}"),
    }
    Ok(0)
}

/// folio's private folder of this user, with the environment that names it.
fn home() -> Result<(Home, Env)> {
    let env: Env = std::env::vars_os().collect();
    let home = Home::of(&env).ok_or_else(|| HostError::Usage("HOME is not set".into()))?;
    Ok((home, env))
}

fn bind(a: &BindArgs) -> Result<i32> {
    let (home, env) = home()?;
    let asked = binding::Asked {
        agent: a.agent,
        name: a.name.clone(),
        program: a.program.clone(),
        directory: match &a.directory {
            Some(d) => d.clone(),
            None => std::env::current_dir()?,
        },
        conversation: a.conversation.clone(),
        access: a.access,
        denied: a.deny.clone(),
        pass_env: a.pass_env.clone(),
    };
    let b = binding::make(&a.file, &asked, &home, &env, host::now())?;
    binding::bind(&a.file, &b, &home, &Me::from_env())?;
    println!("bound {}", b.name);
    Ok(0)
}

fn show_binding(file: &Path, json: bool) -> Result<i32> {
    host::read(file)?;
    let place = home()?.0.place(file)?;
    let b: Option<Binding> = place
        .read(&place.binding())
        .map_err(|e| HostError::Refused(e.to_string()))?;
    let b = b.ok_or_else(|| HostError::NotFound("the document has no agent; `folio agent bind` names one".into()))?;
    if json {
        println!("{}", serde_json::to_string_pretty(&b).unwrap_or_default());
        return Ok(0);
    }
    println!("agent {}", b.name);
    println!("program {}", b.program);
    println!("directory {}", b.directory);
    println!("conversation {}", b.conversation.as_deref().unwrap_or("-"));
    println!("access {}", ops::word(b.access));
    b.denied.iter().for_each(|r| println!("denied {r}"));
    b.pass_env.iter().for_each(|v| println!("variable {v}"));
    Ok(0)
}

#[cfg(all(unix, feature = "window"))]
fn serve(file: &Path, run: &str) -> Result<i32> {
    host::runner::serve(file.to_path_buf(), run)
}

#[cfg(not(all(unix, feature = "window")))]
fn serve(_: &Path, _: &str) -> Result<i32> {
    Err(HostError::Refused("this build of folio calls no agents".into()))
}

fn open(file: &Path, look: &LookArgs, review: bool) -> Result<i32> {
    if Me::from_env().called() {
        return Err(HostError::Refused("the person has the window open already".into()));
    }
    host::read(file)?;
    if !review {
        return crate::open_window(file, Show::Document, look);
    }
    // The review ends at Done, and with it what its caller started; the window goes on.
    #[cfg(unix)]
    let _ = rustix::process::setsid();
    crate::open_window(file, Show::Review, look)
}

fn file_of(cmd: &Command) -> &Path {
    match cmd {
        Command::Ask { file, .. }
        | Command::Reply { file, .. }
        | Command::Answer { file, .. }
        | Command::Kind { file, .. }
        | Command::Report { file, .. }
        | Command::Suggest { file, .. }
        | Command::Revise { file, .. }
        | Command::Add { file, .. }
        | Command::Remove { file, .. }
        | Command::Pick { file, .. }
        | Command::Accept { file, .. }
        | Command::Reject { file, .. }
        | Command::Close { file, .. }
        | Command::Reopen { file, .. }
        | Command::Done { file } => file,
        _ => Path::new(""),
    }
}
