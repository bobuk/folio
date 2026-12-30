//! The commands of the CLI, by kind.

pub mod files;
pub mod list;
pub mod ops;
pub mod parts;
pub mod queue;
pub mod share;
pub mod tasks;
pub mod view;

use std::path::Path;

use clap::CommandFactory;
use folio_core::markdown::Include;

use crate::Show;
use crate::agent::{self as skill, Places};
use crate::cli::{AgentAction, BindArgs, Cli, Command, GroupArg, LookArgs};
use crate::host::binding::{self, Binding};
use crate::host::picks::Said;
use crate::host::{self, DocFile, Home, HostError, Me, Result, catalog};

/// Runs a command; returns its exit code.
pub fn run(cli: &Cli) -> Result<i32> {
    let now = host::now();
    #[cfg(feature = "window")]
    if opens_window(cli) && !Me::from_env().called() {
        crate::notifications::enter();
    }
    let Some(command) = &cli.command else {
        return crate::open_list();
    };
    if let Command::Open {
        file, completed: false, ..
    }
    | Command::Review { file, .. }
    | Command::Wait { file, .. } = command
    {
        spoken(file, now);
    }
    match command {
        Command::New {
            file,
            title,
            force,
            stdin,
            body,
        } => {
            let body = if *stdin { Some("-") } else { body.as_deref() };
            files::new(file.as_deref(), title.as_deref(), *force, body)
        }
        Command::List { group, search, json } => {
            let group = match group {
                GroupArg::Open => catalog::Group::Open,
                GroupArg::Recent => catalog::Group::Recent,
                GroupArg::Done => catalog::Group::Done,
            };
            list::list(group, search.as_deref().unwrap_or_default(), *json)
        }
        Command::Fmt { file, dry_run, ids } => files::fmt(file, *dry_run, *ids),
        Command::Show { file, json } => looked(file, view::show(file, *json)),
        Command::Export {
            file,
            output,
            include_options,
            include_discussion,
        } => {
            let with = Include {
                options: *include_options,
                discussion: *include_discussion,
            };
            looked(file, files::export(file, output, with))
        }
        Command::Check { file } => looked(file, view::check(file)),
        Command::Result { file, json } => looked(file, view::result(file, *json)),
        Command::Pending { file, json } => looked(file, view::pending(file, *json)),
        Command::Wait {
            file,
            since,
            timeout,
            json,
        } => queue::wait(&document(file)?, *since, *timeout, *json),
        Command::Review {
            file,
            context,
            no_window,
            resume,
            ..
        } => queue::review(&document(file)?, context.as_deref(), *no_window, *resume),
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
            let file = &document(file)?;
            let code = match (to, block, event) {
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
                _ => Err(HostError::Usage("give --to MSG, or --block ID --event N".into())),
            };
            finished(file, code)
        }
        Command::Open {
            file,
            look,
            completed: true,
            ..
        } => crate::open_completed(&document(file)?, look),
        Command::Open { file, look, review, .. } => open(file, look, *review),
        Command::Tasks { file, json: true, .. } => looked(file, tasks::print(&document(file)?)),
        Command::Tasks { file, look, .. } => tasks::open(file, look),
        Command::Skill => {
            print!("{}", crate::agent::SKILL);
            Ok(0)
        }
        Command::Agent { action } => agent(action),
        Command::Share { action } => share::run(action),
        Command::Completions { shell } => {
            clap_complete::generate(*shell, &mut Cli::command(), "folio", &mut std::io::stdout());
            Ok(0)
        }
        cmd => {
            let file = file_of(cmd);
            let doc = host::document(file)?;
            let op = ops::op(cmd, &doc, cli.who, now)?.expect("an op command");
            let file = &document(file)?;
            finished(file, ops::run(file, op, &ops::because(cmd)?, now))
        }
    }
}

/// An agent opens a document or listens to it: its conversation can be called back from now on,
/// and its skill is the one of this folio. The command goes on whatever comes of it.
fn spoken(file: &Path, now: i64) {
    let (me, env) = (Me::from_env(), std::env::vars_os().collect());
    if me.called() {
        return;
    }
    if let (Ok(file), Ok(cwd)) = (document(file), std::env::current_dir()) {
        host::speaker::bind(&file, &env, &cwd, &me, now);
    }
    if let Ok(places) = Places::from_env() {
        skill::refresh(&places);
    }
}

fn agent(action: &AgentAction) -> Result<i32> {
    let places = Places::from_env()?;
    let (report, a) = match action {
        AgentAction::Install(a) => (skill::install(&places, a.agent, a.global)?, a),
        AgentAction::Uninstall(a) => (skill::uninstall(&places, a.agent, a.global)?, a),
        AgentAction::Bind(a) => return bind(a),
        AgentAction::Unbind { file } => {
            let was = binding::unbind(&document(file)?, &Me::from_env())?;
            println!("{}", if was { "unbound" } else { "no agent" });
            return Ok(0);
        }
        AgentAction::Binding { file, json } => return show_binding(file, *json),
        AgentAction::Serve { run, file } => return serve(&document(file)?, run),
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

/// The document of a command that writes: it needs folio's own folder.
fn document(file: &Path) -> Result<DocFile> {
    host::read(file)?;
    Home::from_env()?.doc(file)
}

/// After a command that only reads: a document that read well is in the list. It is no error
/// of the command when it cannot be.
fn looked(file: &Path, code: Result<i32>) -> Result<i32> {
    if matches!(code, Ok(0)) {
        listed(&Home::from_env().and_then(|h| h.doc(file)), None);
    }
    code
}

/// After a command that wrote: the document is in the list, and the person hears why the
/// files of an older folio stay.
fn finished(doc: &DocFile, code: Result<i32>) -> Result<i32> {
    if matches!(code, Ok(0)) {
        listed(&Ok(doc.clone()), None);
    }
    Notes::default().say(doc);
    code
}

/// Puts the document into the list; `opened` when somebody opened it. An agent the person called
/// leaves the list to them: their window has the document there, and its sandbox may keep the list
/// from it.
pub(crate) fn listed(doc: &Result<DocFile>, opened: Option<i64>) {
    if Me::from_env().called() {
        return;
    }
    let done = match doc {
        Ok(d) => catalog::used(d, opened).map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    if let Err(e) = done {
        eprintln!("folio: the document is not in the list: {e}");
    }
}

/// What the person should hear about a document's files, each thing once.
#[derive(Default)]
pub(crate) struct Notes(Vec<String>);

impl Notes {
    pub fn say(&mut self, doc: &DocFile) {
        for note in host::store::notes(doc, host::now()).unwrap_or_default() {
            if !self.0.contains(&note) {
                eprintln!("folio: {note}");
                self.0.push(note);
            }
        }
    }
}

fn bind(a: &BindArgs) -> Result<i32> {
    let file = document(&a.file)?;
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
    let b = binding::make(&file, &asked, &std::env::vars_os().collect(), host::now())?;
    binding::bind(&file, &b, &Me::from_env())?;
    println!("bound {}", b.name);
    Ok(0)
}

fn show_binding(file: &Path, json: bool) -> Result<i32> {
    let place = document(file)?.home().place(file)?;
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
fn serve(file: &DocFile, run: &str) -> Result<i32> {
    host::runner::serve(file, run)
}

#[cfg(not(all(unix, feature = "window")))]
fn serve(_: &DocFile, _: &str) -> Result<i32> {
    Err(HostError::Refused("this build of folio calls no agents".into()))
}

fn open(file: &Path, look: &LookArgs, review: bool) -> Result<i32> {
    if Me::from_env().called() {
        return Err(HostError::Refused("the person has the window open already".into()));
    }
    if !review {
        return crate::open_window(&opened(file)?, Show::Document, look);
    }
    let file = document(file)?;
    // Its review waits for the mark of this version ([`host::processes`]).
    drop(host::store::lock(&file, host::now())?);
    // The review ends at Done, and with it what its caller started; the window goes on.
    #[cfg(unix)]
    let _ = rustix::process::setsid();
    crate::open_window(&file, Show::Review, look)
}

/// This very process becomes a window.
#[cfg(feature = "window")]
fn opens_window(cli: &Cli) -> bool {
    matches!(
        cli.command,
        None | Some(Command::Open { .. } | Command::Tasks { json: false, .. })
    )
}

/// The document of a window that opens now: it is in the list as opened, and an older folio's
/// files move, when they may; else the window works with them.
fn opened(file: &Path) -> Result<DocFile> {
    let doc = document(file)?;
    drop(host::store::lock(&doc, host::now())?);
    listed(&Ok(doc.clone()), Some(host::now()));
    Notes::default().say(&doc);
    Ok(doc)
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
