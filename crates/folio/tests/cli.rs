//! The CLI end to end, each test in its own temp folder: the ops with their preconditions
//! and the exit codes of SPEC §5, `new`, `fmt`, `check`, `show`, `result`, `pending`.

use std::path::{Path, PathBuf};

use rstest::rstest;

mod common;
use common::{Sandbox, folio, sandbox};

const PLAN: &str = "## Goal {#goal .goal}

Keep drafts next to the code.

## Name {#r1 .decision waits=norec}

How do we call it?

- [ ] a) folio {rec}
- [ ] b) quill
- own:

## Plan {#p1 depends_on=r1}

Write the CLI.
";

fn plan(dir: &Path) -> PathBuf {
    let r = folio(dir, &["new", "plan.md", "--title", "Drafts", "-"], Some(PLAN));
    assert_eq!(r.code, 0, "{}", r.err);
    dir.join("plan.md")
}

fn version(dir: &Path, block: &str) -> String {
    let r = folio(dir, &["show", "plan.md", "--json"], None);
    let v: serde_json::Value = serde_json::from_str(&r.out).unwrap();
    v["versions"][block].as_str().unwrap().to_string()
}

#[test]
fn a_discussion_runs_from_question_to_done() {
    let d = sandbox();
    let dir = &d.path();
    plan(dir);
    let r = folio(
        dir,
        &["ask", "plan.md", "goal", "--quote", "next to the code", "why here?"],
        None,
    );
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "thread t0001\nmessage t0001.1\n"),
        "{}",
        r.err
    );
    let r = folio(dir, &["pending", "plan.md", "--json"], None);
    let p: serde_json::Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!(p[0]["message"], "t0001.1");
    assert_eq!(p[0]["quote"], "next to the code");
    assert_eq!(p[0]["anchor"]["state"], "resolved");

    let r = folio(
        dir,
        &["answer", "plan.md", "--to", "t0001.1", "-"],
        Some("So the agent sees it.\n"),
    );
    assert_eq!(r.out, "message t0001.2\n");
    let again = folio(
        dir,
        &["answer", "plan.md", "--to", "t0001.1", "So the agent sees it."],
        None,
    );
    assert_eq!(
        (again.code, again.out.as_str()),
        (0, ""),
        "the same answer again changes nothing"
    );
    assert_eq!(folio(dir, &["pending", "plan.md"], None).out, "");

    let base = version(dir, "goal");
    let r = folio(
        dir,
        &[
            "suggest",
            "plan.md",
            "--to",
            "t0001.1",
            "--base",
            &base,
            "in the repository",
        ],
        None,
    );
    assert!(r.out.starts_with("suggestion s0001 proposed"), "{}{}", r.out, r.err);
    let r = folio(dir, &["accept", "plan.md", "s0001"], None);
    assert_eq!(r.code, 0, "{}", r.err);
    let text = std::fs::read_to_string(dir.join("plan.md")).unwrap();
    assert!(text.contains("Keep drafts in the repository."), "{text}");

    let r = folio(dir, &["done", "plan.md"], None);
    assert_eq!(r.code, 4, "the decision waits for the person");
    assert!(r.err.contains("waiting decisions: r1"), "{}", r.err);
    folio(dir, &["pick", "plan.md", "r1", "b", "--as", "person"], None);
    let r = folio(dir, &["done", "plan.md"], None);
    assert_eq!(r.code, 4);
    assert!(r.err.contains("blocks to rewrite: p1"), "{}", r.err);
    let base = version(dir, "p1");
    let r = folio(
        dir,
        &["revise", "plan.md", "p1", "--base", &base, "Write the quill CLI."],
        None,
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let r = folio(dir, &["done", "plan.md"], None);
    assert_eq!((r.code, r.out.as_str()), (0, "done\n"), "{}", r.err);

    let r = folio(dir, &["result", "plan.md", "--json"], None);
    let out: serde_json::Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!(out["state"], "done");
    assert_eq!(out["decisions"][0]["choice"]["label"], "b");
    assert_eq!(out["suggestions"][0]["status"], "accepted");

    let late = folio(dir, &["answer", "plan.md", "--to", "t0001.1", "late"], None);
    assert_eq!(late.code, 4, "after Done an answer is refused");
    assert!(
        late.out.contains("\"state\": \"done\""),
        "with the result: {}",
        late.out
    );
    let check = folio(dir, &["check", "plan.md"], None);
    assert_eq!(check.code, 0, "{}", check.out);
}

#[rstest]
#[case(&["show", "nope.md"], 3)]
#[case(&["show", "plain.md"], 0)]
#[case(&["show", "newer.md"], 6)]
#[case(&["ask", "newer.md", "a", "x"], 6)]
#[case(&["export", "newer.md", "--output", "copy.md"], 6)]
#[case(&["export", "broken.md", "--output", "copy.md"], 7)]
#[case(&["export", "plan.md", "--output", "plain.md"], 4)]
#[case(&["check", "plain.md"], 6)]
#[case(&["check", "broken.md"], 7)]
#[case(&["answer", "broken.md", "--to", "t0001.1", "x"], 7)]
#[case(&["answer", "plan.md", "--to", "t0009.1", "x"], 3)]
#[case(&["answer", "plan.md", "--to", "nonsense", "x"], 2)]
#[case(&["revise", "plan.md", "p1", "--base", "00000000000000000000000000000000", "x"], 5)]
#[case(&["pick", "plan.md", "r1", "z"], 3)]
#[case(&["frobnicate"], 2)]
#[case(&["reject", "plan.md", "s0001"], 3)]
#[case(&["new", "plan.md"], 4)]
fn each_failure_has_its_exit_code(#[case] args: &[&str], #[case] code: i32) {
    let d = sandbox();
    plan(&d.path());
    std::fs::write(d.path().join("plain.md"), "# Just markdown\n").unwrap();
    std::fs::write(d.path().join("newer.md"), "---\nfolio: 2\n---\n\n## A {#a}\n").unwrap();
    std::fs::write(
        d.path().join("broken.md"),
        "---\nfolio: 1\n---\n\n## A {#a}\n\nx\n\n## A {#a}\n\ny\n",
    )
    .unwrap();
    let r = folio(&d.path(), args, None);
    assert_eq!(r.code, code, "{}{}", r.out, r.err);
}

#[test]
fn a_stale_precondition_names_the_current_version() {
    let d = sandbox();
    plan(&d.path());
    let now = version(&d.path(), "p1");
    let r = folio(
        &d.path(),
        &[
            "revise",
            "plan.md",
            "p1",
            "--base",
            "00000000000000000000000000000000",
            "x",
        ],
        None,
    );
    assert!(r.err.contains(&now), "{}", r.err);
}

#[test]
fn check_reports_lines() {
    let d = sandbox();
    std::fs::write(
        d.path().join("broken.md"),
        "---\nfolio: 1\n---\n\n## D {#d .decision}\n\n- [x] a) one\n- [x] b) two\n",
    )
    .unwrap();
    let r = folio(&d.path(), &["check", "broken.md"], None);
    assert_eq!(r.out, "broken.md:8: error[decision]: a decision has at most one [x]\n");
}

/// A file of plan.md's state.
fn state(d: &Sandbox, name: &str) -> String {
    std::fs::read_to_string(d.doc("plan.md").state().join(name)).unwrap()
}

#[test]
fn new_leaves_the_ignore_file_and_the_folder_as_they_were() {
    let d = sandbox();
    common::git(&d.path());
    std::fs::create_dir(d.path().join("docs")).unwrap();
    std::fs::write(d.path().join(".gitignore"), "/target\n").unwrap();
    let r = folio(&d.path(), &["new", "docs/plan.md", "--title", "X"], None);
    assert_eq!((r.code, r.out.as_str()), (0, "docs/plan.md\n"), "{}", r.err);
    assert_eq!(
        common::names(&d.path()),
        [".git", ".git/HEAD", ".gitignore", "docs", "docs/plan.md"]
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join(".gitignore")).unwrap(),
        "/target\n"
    );
    assert!(d.doc("docs/plan.md").state().join("base").exists());
}

#[test]
fn fmt_makes_a_file_folio_and_shows_the_change_first() {
    let d = sandbox();
    let src = "# Plan\n\nText.\n\n## Part\n\nMore.\n";
    std::fs::write(d.path().join("p.md"), src).unwrap();
    let r = folio(&d.path(), &["fmt", "p.md", "--ids", "--dry-run"], None);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.out.contains("+folio: 1") && r.out.contains("+# Plan {#b1}"),
        "{}",
        r.out
    );
    assert_eq!(
        std::fs::read_to_string(d.path().join("p.md")).unwrap(),
        src,
        "dry run writes nothing"
    );
    folio(&d.path(), &["fmt", "p.md", "--ids"], None);
    let text = std::fs::read_to_string(d.path().join("p.md")).unwrap();
    assert_eq!(
        text,
        "---\nfolio: 1\n---\n\n# Plan {#b1}\n\nText.\n\n## Part {#b2}\n\nMore.\n"
    );
    assert_eq!(folio(&d.path(), &["check", "p.md"], None).code, 0);
}

#[test]
fn fmt_refuses_ids_that_would_move_threads() {
    let d = sandbox();
    let src = "---\nfolio: 1\n---\n\n## A {#a}\n\nx\n\n### Sub\n\nq> {#t0001.1}\nq> about sub\n";
    std::fs::write(d.path().join("p.md"), src).unwrap();
    let r = folio(&d.path(), &["fmt", "p.md", "--ids"], None);
    assert_eq!(r.code, 4, "{}", r.err);
    assert!(r.err.contains("t0001"), "{}", r.err);
}

#[test]
fn fmt_writes_id_lines_for_questions_typed_by_hand() {
    let d = sandbox();
    std::fs::write(
        d.path().join("p.md"),
        "---\nfolio: 1\n---\n\n## A {#a}\n\nx\n\nq> why?\n",
    )
    .unwrap();
    assert_eq!(folio(&d.path(), &["pending", "p.md"], None).out, "t0001.1 in a: why?\n");
    folio(&d.path(), &["fmt", "p.md"], None);
    let text = std::fs::read_to_string(d.path().join("p.md")).unwrap();
    assert!(text.ends_with("q> {#t0001.1}\nq> why?\n"), "{text}");
}

#[test]
fn add_and_revise_take_decision_bodies_as_the_file_has_them() {
    let d = sandbox();
    plan(&d.path());
    let body = "Which store?\n\n- [ ] a) SQLite {rec}\n- [ ] b) Files\n- own:";
    let r = folio(
        &d.path(),
        &[
            "add",
            "plan.md",
            "r2",
            "--after",
            "r1",
            "--decision",
            "--waits",
            "scope",
            "--heading",
            "Store",
            "-",
        ],
        Some(body),
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let r = folio(&d.path(), &["pick", "plan.md", "r2", "a"], None);
    assert_eq!(r.code, 0, "{}", r.err);
    let text = std::fs::read_to_string(d.path().join("plan.md")).unwrap();
    assert!(
        text.contains("## Store {#r2 .decision waits=scope by=agent}\n\nWhich store?\n\n- [x] a) SQLite {rec}\n"),
        "{text}"
    );
    let show = folio(&d.path(), &["show", "plan.md"], None);
    assert!(show.out.contains("holds: waiting decisions: r1, r2"), "{}", show.out);
}

#[test]
fn working_and_skill_speak_to_the_agent() {
    let d = sandbox();
    plan(&d.path());
    folio(&d.path(), &["ask", "plan.md", "goal", "why?"], None);
    let r = folio(
        &d.path(),
        &["working", "plan.md", "--to", "t0001.1", "--note", "reads src"],
        None,
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let status = state(&d, "status.json");
    assert!(status.contains("reads src"), "{status}");
    folio(&d.path(), &["answer", "plan.md", "--to", "t0001.1", "here"], None);
    let status = state(&d, "status.json");
    assert!(!status.contains("reads src"), "an answer ends the work: {status}");
    let skill = folio(&d.path(), &["skill"], None).out;
    assert!(skill.contains("folio review <file> --no-window --json") && skill.contains("folio wait <file> --since"));
}

#[test]
fn completions_name_the_commands() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_folio"))
        .args(["completions", "bash"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let script = String::from_utf8(out.stdout).unwrap();
    for name in ["review", "answer", "completions"] {
        assert!(script.contains(name), "no `{name}`");
    }
}
