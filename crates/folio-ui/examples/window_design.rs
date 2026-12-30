//! The document window in the states of its design (SPEC §7), over made-up documents:
//! `cargo run -p folio-ui --example window_design -- OUT` draws each of them into the folder `OUT`,
//! at three widths, light and dark, with no window. `-- --open held` opens one in a real window.
//! Nothing is saved, and no agent is started.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use folio_core::tasks::{Approval, Destination, Edit, EditError, Preview, Record, Refusal, Relations, Report};
use folio_core::{Document, Kind, MessageId, Op, Policy, ThreadId};
use folio_ui::sample::design;
use folio_ui::{
    Action, After, AgentStatus, Calling, Completed, CompletionPanel, Host, Lang, LookChoice, MemoryHost, Mode, Notify,
    Offer, Options, Saved, TaskDesk, TaskWork, Terms, Window, completion,
};
use rune::{App, Env, Runtime, encode_png_rgba8};

/// The state, its document, and what is pressed in it before the picture.
const STATES: &[(&str, &[&str])] = &[
    ("waiting", &[]),
    ("held", &[]),
    ("held-list", &["remaining"]),
    ("outline", &["nav-outline"]),
    ("silent", &[]),
    ("ready", &[]),
    ("empty", &[]),
    ("done", &[]),
    ("tasks", &["done-tasks"]),
];
const SIZES: [(f32, f32); 3] = [(640.0, 760.0), (900.0, 800.0), (1280.0, 860.0)];

fn now() -> i64 {
    1_000_000
}

/// A desk that knows the tasks of the document and creates none.
struct Nobody(Document);

impl TaskDesk for Nobody {
    fn preview(&self) -> Result<Preview, String> {
        let mut record = Record::new("0123456789abcdef".into());
        record.destination = Some(Destination::Markdown {
            file: "library-tasks.md".into(),
        });
        record.report = Some(Report::ready(Relations::Text));
        Ok(Preview::of(&self.0, &record, &[], false))
    }
    fn watch(&self, _: Notify) {}
    fn work(&self) -> Option<TaskWork> {
        None
    }
    fn refused(&self) -> Option<Refusal> {
        None
    }
    fn edit(&self, _: &Edit) -> Result<(), EditError> {
        Ok(())
    }
    fn choose(&self, _: &Destination) -> Result<(), EditError> {
        Ok(())
    }
    fn create(&self, _: &Approval) {}
    fn place(&self, _: &str) -> Option<std::path::PathBuf> {
        None
    }
}

/// An agent whose reader polls and says nothing since the questions.
fn silent(d: &Document) -> AgentStatus {
    let first = |t: &ThreadId| MessageId::new(t.clone(), 1);
    AgentStatus {
        last_seen: Some(now()),
        since: Some(now() - 600),
        asked: d
            .threads
            .iter()
            .map(|t| (first(&t.id), now() - 300))
            .collect::<BTreeMap<_, _>>(),
        ..AgentStatus::default()
    }
}

fn calling() -> Calling {
    Calling {
        offer: Offer::Ready {
            terms: Terms {
                agent: "Claude Code".into(),
                program: "/opt/agent/bin/agent".into(),
                real: None,
                directory: "/work/library".into(),
                actions: vec![Action::ReadFolder, Action::EditFolder],
                mark: "example".into(),
            },
            agreed: false,
            conversation: true,
        },
        run: None,
        failure: None,
    }
}

fn host(state: &str) -> MemoryHost {
    let doc = match state {
        "waiting" | "outline" => design::waiting(),
        "ready" | "done" | "tasks" => design::ready(),
        "empty" => design::empty(),
        _ => design::held(),
    };
    // By the rules of a standalone document a question does not hold it.
    let policy = if state.starts_with("held") || state == "silent" {
        Policy::cm()
    } else {
        Policy::standalone()
    };
    let host = MemoryHost::new(doc.clone(), policy)
        .with_navigation()
        .with_instructions()
        .with_decision_parts()
        .with_threads_beside()
        .with_document_path("/work/library/plan.md");
    if state == "silent" {
        host.set_agent(|a| *a = silent(&doc));
        host.set_calling(Some(calling()));
    }
    if state == "done" {
        host.apply(Op::person(Kind::Done { at: now() }))
            .expect("a ready document");
    }
    host.with_tasks(Arc::new(Nobody(doc)))
}

fn options(mode: Mode) -> Options {
    Options {
        lang: Lang::Ru,
        look: LookChoice {
            mode: Some(mode),
            ..LookChoice::default()
        },
        ..Options::default()
    }
}

/// A press makes its change, and its motion ends.
fn settle<S: 'static>(rt: &mut Runtime<S>) {
    for _ in 0..3 {
        rt.frame(2.0);
    }
}

fn save<S: 'static>(rt: &mut Runtime<S>, root: &str, to: &Path) {
    let p = rt.capture_subtree_pixels(root).expect("a picture");
    let (w, h) = p.size();
    let png = encode_png_rgba8(w, h, &p.rgba()).expect("a PNG");
    std::fs::write(to, png).expect("a folder to write to");
}

fn draw(out: &Path) {
    for mode in [Mode::Light, Mode::Dark] {
        let shade = if mode == Mode::Dark { "dark" } else { "light" };
        for (state, presses) in STATES {
            for size in SIZES {
                let (host, options) = (host(state), options(mode));
                let mut rt = App::new(folio_ui::spec())
                    .init(move || Window::with_clock(host, options, now))
                    .headless_runtime(size, Env::new(mode == Mode::Dark, 2.0));
                rt.frame(0.0);
                settle(&mut rt);
                for key in *presses {
                    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no `{key}` in {state}"));
                    rt.pointer_down(x, y);
                    rt.pointer_up(x, y);
                    settle(&mut rt);
                }
                save(
                    &mut rt,
                    "kit-root",
                    &out.join(format!("{state}-{}-{shade}.png", size.0)),
                );
            }
        }
        for (name, after, error) in [
            ("panel", After::Reopen, false),
            ("panel-accepted", After::Open, false),
            ("panel-error", After::Reopen, true),
        ] {
            let mut rt = App::new(completion::spec())
                .init(move || panel(after, mode, error))
                .headless_runtime((380.0, 160.0), Env::new(mode == Mode::Dark, 2.0));
            rt.frame(0.0);
            rt.frame(1.0);
            if error {
                let (x, y) = rt.find("completed-action").expect("the button");
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                rt.frame(2.0);
            }
            save(&mut rt, "completed", &out.join(format!("{name}-{shade}.png")));
        }
    }
}

fn panel(after: After, mode: Mode, fails: bool) -> CompletionPanel {
    let what = Completed {
        title: design::ready().meta.title,
        lang: Lang::Ru,
        after,
    };
    let open = move || match fails {
        true => Err("файл занят другой программой".to_owned()),
        false => Ok(()),
    };
    CompletionPanel::new(what, (options(mode).look, Saved::default()), Arc::new(open))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--open", state] => folio_ui::run_with_args(host(state), options(Mode::System), Vec::new()),
        [out] => draw(Path::new(out)),
        _ => panic!("usage: window_design OUT | --open STATE"),
    }
}
