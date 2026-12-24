//! `folio tasks`: the same preview as the window's, for a reader that can change nothing.

mod common;
mod task_common;

use std::process::{Command, Stdio};

use common::folio;
use folio::commands::tasks::inspect;
use folio::host;
use folio_core::markdown::parse;
use folio_core::tasks::Preview;
use rstest::rstest;
use serde_json::Value;
use task_common::*;

fn printed(w: &World) -> Value {
    let r = folio(w.path(), &["tasks", "plan.md", "--json"], None);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", r.out);
    serde_json::from_str(&r.out).unwrap()
}

/// What the window of this file shows.
#[cfg(feature = "window")]
fn shown(w: &World) -> Preview {
    use folio::host::tasks::desk::WindowDesk;
    use folio_ui::{Options, Window};
    let host = folio::window::FileHost::new(&w.file()).with_tasks(WindowDesk::new(w.desk()));
    let window = Window::with_clock(host, Options::default(), || T).with_tasks_open();
    window.task_preview().unwrap().clone()
}

#[cfg(feature = "window")]
#[test]
fn the_json_is_the_preview_of_the_window_before_and_after_a_part_was_made() {
    use folio_core::tasks::TaskState;

    let w = world();
    let same = |w: &World| {
        let json = printed(w);
        assert_eq!(json, serde_json::to_value(shown(w)).unwrap());
        serde_json::from_value::<Preview>(json).unwrap()
    };
    assert!(same(&w).destination.is_none());
    let d = w.at(&issues());
    retitle(&d, "Release", "Publish");
    let p = same(&w);
    assert_eq!((p.outgoing.len(), p.tasks[2].task.title.as_str()), (3, "Publish"));

    w.fake.will(&[Act::Make, Act::Refuse("no network")]);
    press(&d).unwrap();
    let p = same(&w);
    let TaskState::Created { made, .. } = &p.tasks[0].state else {
        panic!("{:?}", p.tasks[0].state)
    };
    assert_eq!(made.link.as_deref(), Some("https://github.com/acme/notes/issues/7"));
    assert!(matches!(&p.tasks[1].state, TaskState::Failed { error } if error == "no network"));
    assert!(matches!(&p.tasks[2].state, TaskState::Blocked { by } if by == &[p.tasks[1].task.id.clone()]));
    let sources: Vec<_> = p
        .tasks
        .iter()
        .map(|t| (t.task.sources[0].block.as_str(), t.task.sources[0].item))
        .collect();
    assert_eq!(sources, [("steps", Some(1)), ("steps", Some(2)), ("release", None)]);
}

#[test]
fn an_unfinished_document_says_what_it_waits_for() {
    let open = PLAN
        .replace("state: done\ndone_at: 1000", "state: open")
        .replace("{#store .decision by=agent}", "{#store .decision waits=norec}")
        .replace("- [x] a)", "- [ ] a)");
    let w = with(&open);
    let r = folio(w.path(), &["tasks", "plan.md", "--json"], None);
    assert_eq!(r.code, 4);
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!(v["error"]["code"], "unfinished");
    assert_eq!(v["error"]["readiness"]["waiting"][0], "store");
    assert!(r.err.contains("not done") && r.err.contains("store"), "{}", r.err);
    // No window opens for it either.
    let r = folio(w.path(), &["tasks", "plan.md"], None);
    assert_eq!((r.code, r.out.as_str()), (4, ""));
    assert!(r.err.contains("not done"), "{}", r.err);
}

#[rstest]
#[case("--yes")]
#[case("--create")]
#[case("--approve")]
#[case("--publish")]
#[case("--force")]
#[case("--to=markdown:TODO.md")]
fn no_option_creates_a_task(#[case] option: &str) {
    let w = world();
    w.at(&todo());
    let r = folio(w.path(), &["tasks", "plan.md", "--json", option], None);
    assert_eq!(r.code, 2, "{}", r.out);
    assert!(!w.path().join("TODO.md").exists());
}

/// A record, a stdin and variables that say yes, with a `cm` and a `gh` that would tell.
#[cfg(unix)]
#[test]
fn no_input_and_no_variable_creates_a_task_and_no_command_starts() {
    let w = world();
    w.at(&todo());
    let trap = w.path().join("trap");
    std::fs::create_dir(&trap).unwrap();
    for name in ["cm", "gh"] {
        let script = format!("#!/bin/sh\ntouch '{}/called'\n", trap.display());
        std::fs::write(trap.join(name), script).unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(trap.join(name), mode).unwrap();
    }
    let run = |args: &[&str]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_folio"))
            .args(args)
            .current_dir(w.path())
            .env("PATH", &trap)
            .env("FOLIO_APPROVE", "1")
            .env("FOLIO_TASKS_CREATE", "yes")
            .env("CI", "true")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = std::io::Write::write_all(
            &mut child.stdin.take().unwrap(),
            b"{\"approve\":true,\"publish\":true}\ny\n",
        );
        child.wait_with_output().unwrap()
    };
    let before = w.read(".folio/plan.md.tasks.json");
    assert_eq!(run(&["tasks", "plan.md", "--json"]).status.code(), Some(0));
    assert_eq!(w.read(".folio/plan.md.tasks.json"), before);

    let approving = before.replacen('{', "{\n  \"approval\": {\"publish\": true},", 1);
    std::fs::write(w.path().join(".folio/plan.md.tasks.json"), &approving).unwrap();
    let r = run(&["tasks", "plan.md", "--json"]);
    assert_eq!(r.status.code(), Some(4), "a record with an approval is no record");
    assert_eq!(w.read(".folio/plan.md.tasks.json"), approving);
    assert!(!trap.join("called").exists() && !w.path().join("TODO.md").exists());
}

#[test]
fn a_called_agent_reads_the_tasks_and_opens_no_window() {
    let w = world();
    let r = Command::new(env!("CARGO_BIN_EXE_folio"))
        .args(["tasks", "plan.md"])
        .current_dir(w.path())
        .env("FOLIO_RUN", "0123456789abcdef")
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&r.stderr).contains("--json"));
}

#[test]
fn a_look_at_the_tasks_writes_nothing() {
    let w = world();
    inspect(&w.file()).unwrap();
    let names: Vec<_> = std::fs::read_dir(w.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["plan.md"]);
}

/// A document of the first folio: messages with no kind, a decision with no option ids.
const LEGACY: &str = "---\nfolio: 1\ntitle: Tea\nstate: done\ndone_at: 1000\nowner: someone\n---\n\nBefore the first heading.\n\n## Steps {#steps}\n\n1.  Boil   water.\n2. Pour it.\n\nq> {#t0001.1 «Boil   water» closed}\nq> Why boil?\na> {#t0001.2 re=t0001.1}\na> For the leaves.\n\n## Cups {#cups .decision}\n\nWhich cups?\n\n- [x] Glass\n- [ ] Clay\n- own:\n";

#[test]
fn an_old_document_keeps_every_byte_and_its_result() {
    let p = parse(LEGACY);
    assert_eq!(p.print(&p.doc), LEGACY);
    let w = with(LEGACY);
    let result = || folio(w.path(), &["result", "plan.md", "--json"], None).out;
    let before = result();
    let v: Value = serde_json::from_str(&before).unwrap();
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, RESULT);
    let doc = host::read(&w.file()).unwrap().doc;
    assert_eq!(v, serde_json::to_value(doc.outcome()).unwrap());

    let p: Preview = serde_json::from_value(printed(&w)).unwrap();
    let titles: Vec<_> = p.tasks.iter().map(|t| t.task.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Boil   water", "Pour it"].map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
    );
    assert!(p.unmatched_instructions.is_empty(), "an old question is no instruction");
    press(&w.at(&todo())).unwrap();
    assert_eq!(w.read("plan.md"), LEGACY, "the tasks change no byte of the document");
    assert_eq!(result(), before);
}

/// The parts of a result, as agents read it since before there were tasks.
const RESULT: [&str; 11] = [
    "revision",
    "title",
    "state",
    "done_at",
    "tldr",
    "blocks",
    "decisions",
    "suggestions",
    "open_threads",
    "instructions",
    "inherited",
];
