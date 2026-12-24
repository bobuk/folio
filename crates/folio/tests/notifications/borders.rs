//! What notifications leave as it was: the documents, the files about them, what the agent hears,
//! and folio with no window.

use std::sync::Arc;

use folio::host::{self, DocFile, Reader};
use folio::window::FileHost;
use folio_core::{Kind, MessageKind, Op, ThreadId};
use folio_ui::{Host, Lang, NotificationDesk, NotificationMode, Options, Window};
use rstest::rstest;
use rune::{App, Env};

use crate::common::{Sandbox, folio, names, sandbox, tree};
use crate::fake::{Opened, System, Win, clock};

const FOLIO: &str = include_str!("../../../folio-core/tests/clean/folio.md");
const PLAIN: &str = include_str!("../../../folio-core/tests/clean/plain.md");
const PLAN: &str = "---\nfolio: 1\ntitle: Notes\n---\n\n## Goal {#goal}\n\nNotes stay here.\n";

fn plan(s: &Sandbox, text: &str) -> DocFile {
    std::fs::write(s.path().join("plan.md"), text).unwrap();
    s.doc("plan.md")
}

/// The files of folio 0.1.0 beside the document.
fn old_files(s: &Sandbox, text: &str) {
    let dir = s.path().join(".folio");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(s.path().join("plan.md.lock"), "").unwrap();
    std::fs::write(dir.join("plan.base"), text).unwrap();
    std::fs::write(dir.join("plan.events"), "").unwrap();
}

#[rstest]
#[case::folio(FOLIO, false)]
#[case::ordinary(PLAIN, false)]
#[case::windows_line_ends(
    "---\r\nfolio: 1\r\ntitle: Notes\r\n---\r\n\r\n## Goal {#goal}\r\n\r\nHere.  \r\n",
    false
)]
#[case::old_files(PLAN, true)]
fn a_window_with_notifications_changes_no_byte_beside_the_document(#[case] text: &str, #[case] old: bool) {
    let s = sandbox();
    let doc = plan(&s, text);
    if old {
        old_files(&s, text);
    }
    let before = tree(&s.path());
    let system = System::default();
    let mut w = Win::open(&doc, &system, &Opened::default());
    w.desk.set_mode(NotificationMode::All).unwrap();
    w.read();
    w.after(2.0);
    w.desk.close();
    drop(w);
    assert!(tree(&s.path()) == before, "{:?}", names(&s.path()));
    assert!(system.asked().requests.is_empty());
}

/// The same steps with a window that notifies, and with one that does not.
#[test]
fn the_agent_hears_the_same_with_and_without_notifications() {
    let heard = [true, false].map(|notifies| {
        let s = sandbox();
        let doc = plan(&s, PLAN);
        let system = System::default();
        let mut with = notifies.then(|| Win::open(&doc, &system, &Opened::default()));
        let mut without = (!notifies).then(|| {
            let host = FileHost::new(&doc);
            assert!(host.notifications().is_none());
            let options = Options {
                lang: Lang::En,
                ..Options::default()
            };
            App::new(folio_ui::spec())
                .init(move || Window::with_clock(host, options, clock))
                .headless_runtime((900.0, 480.0), Env::new(true, 1.0))
        });
        let thread = ThreadId::from_number(1).unwrap();
        let ask = Kind::Ask {
            thread: None,
            block: "goal".into(),
            range: None,
            text: "Why?".into(),
            kind: MessageKind::Question,
        };
        let reply = Kind::Reply {
            thread: thread.clone(),
            text: "And then?".into(),
            kind: MessageKind::Question,
        };
        let answer = Kind::Answer {
            thread,
            to: None,
            text: "Because.".into(),
        };
        let ops = [Op::person(ask), Op::agent(answer), Op::person(reply)];
        for op in ops {
            host::apply(&doc, op, clock()).unwrap();
            if let Some(w) = &mut with {
                w.read();
                w.after(2.0);
            }
            if let Some(rt) = &mut without {
                rt.update(|s, _| s.reload());
                rt.frame(2.0);
            }
        }
        if notifies {
            assert_eq!(system.asked().requests.len(), 1, "it did notify");
        }
        let events = Reader::wait(&doc, Some(0)).poll(clock()).unwrap();
        assert_eq!(events.len(), 2, "{events:?}");
        (format!("{events:?}"), std::fs::read_to_string(&*doc).unwrap())
    });
    assert_eq!(heard[0], heard[1]);
}

#[test]
fn a_command_without_a_window_leaves_no_trace_of_notifications() {
    let s = sandbox();
    plan(&s, PLAN);
    let run = |args: &[&str]| {
        let r = folio(&s.path(), args, None);
        assert_eq!(r.code, 0, "{args:?}: {}", r.err);
        r.out
    };
    run(&["show", "plan.md"]);
    run(&["ask", "plan.md", "goal", "Why?"]);
    run(&["answer", "plan.md", "--to", "t0001.1", "Because."]);
    run(&["done", "plan.md"]);
    let out = run(&["review", "plan.md", "--no-window", "--json"]);
    let last: serde_json::Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
    assert_eq!(
        (&last["event"], &last["result"]["state"]),
        (&"result".into(), &"done".into())
    );
    let state = names(s.home().state());
    assert!(
        !state
            .iter()
            .any(|n| n.starts_with("notifications") || n.starts_with("app")),
        "{state:?}"
    );
}

/// The build itself, with `--no-default-features`, is a check of its own in the CI.
#[test]
fn the_system_libraries_come_only_with_the_window() {
    let manifest = include_str!("../../Cargo.toml");
    let window = manifest.lines().find(|l| l.starts_with("window = ")).map_or_else(
        || {
            manifest
                .split("\nwindow = [")
                .nth(1)
                .unwrap()
                .split(']')
                .next()
                .unwrap()
        },
        |l| l,
    );
    let default = manifest.lines().find(|l| l.starts_with("default = ")).unwrap();
    for lib in ["rune-notify", "rune-dbus"] {
        assert!(window.contains(&format!("dep:{lib}")), "{lib}");
        assert!(!default.contains(lib));
        let lines: Vec<_> = manifest.lines().filter(|l| l.starts_with(lib)).collect();
        assert!(
            !lines.is_empty() && lines.iter().all(|l| l.contains("optional = true")),
            "{lines:?}"
        );
    }
}

#[test]
fn a_mode_is_no_business_of_a_document() {
    let s = sandbox();
    let doc = plan(&s, PLAN);
    let system = System::default();
    let d = folio::notifications::WindowNotifications::new(&doc, Arc::new(system), Opened::default().opener(), clock);
    let before = tree(&s.path());
    let kept = || doc.state().is_dir().then(|| tree(doc.state()));
    let about = kept();
    d.set_mode(NotificationMode::Nothing).unwrap();
    assert!(tree(&s.path()) == before && kept() == about);
    assert!(s.home().state().join("notifications.json").is_file());
}
