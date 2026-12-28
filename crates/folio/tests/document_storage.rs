//! Where documents and folio's own files go (SPEC §4): a new document in its project's
//! `.folio/` or in `~/folio/`, or exactly where the person says; folio's own files in one
//! folder of the person's, never in a project or a repository.

mod common;

use std::path::{Path, PathBuf};
use std::process::Stdio;

use common::{Run, Sandbox, command, folio, folio_env, git, names, sandbox, tree};
use folio::host::binding::Env;
use folio::host::home::Platform;
use folio::host::store::Service;
use folio::host::tasks::Desk;
use folio::host::{self, Home, HostError, Paths, changes, events, history};
use folio_core::tasks::Destination;
use folio_core::{Kind, Op};
use rstest::rstest;

const BODY: &str = "## Goal {#goal}\n\nKeep notes.\n\n## Store {#store .decision}\n\nWhere?\n\n- [ ] a) Here\n- [ ] b) There\n- own:\n";

fn mkdir(p: &Path) {
    std::fs::create_dir_all(p).unwrap();
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn ok(r: &Run) -> &str {
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    r.out.trim_end()
}

/// The mark of a project at `root`: `.git` as a folder, as the file of a worktree, or `.jj`.
fn mark(root: &Path, kind: &str) {
    mkdir(root);
    match kind {
        "file" => std::fs::write(root.join(".git"), "gitdir: /elsewhere\n").unwrap(),
        ".git" => git(root),
        name => mkdir(&root.join(name)),
    }
}

#[rstest]
fn a_new_document_goes_to_the_folder_of_the_nearest_project(#[values(".git", "file", ".jj")] kind: &str) {
    let d = sandbox();
    let app = d.path().join("app");
    mark(&d.path(), ".git");
    mark(&app, kind);
    let deep = app.join("src/deep");
    mkdir(&deep);
    let args = ["new", "--title", "План: шаг 1", "--stdin"];
    let r = folio(&deep, &args, Some(BODY));
    let want = app.join(".folio/план-шаг-1.md");
    assert_eq!(ok(&r), want.to_str().unwrap(), "the printed path is the file's");
    assert!(read(&want).contains("title: \"План: шаг 1\"") || read(&want).contains("title: 'План: шаг 1'"));
    assert!(read(&want).ends_with(BODY));
    let second = folio(&deep, &args, Some("## Other {#o}\n\nx\n"));
    assert_eq!(ok(&second), app.join(".folio/план-шаг-1-2.md").to_str().unwrap());
    assert!(read(&want).ends_with(BODY), "the first one was written over");
    assert_eq!(
        ok(&folio(&deep, &["new"], None)),
        app.join(".folio/plan.md").to_str().unwrap()
    );
    assert!(!d.path().join(".folio").exists(), "not the nearest project");
    assert_eq!(folio(&deep, &["check", ok(&r)], None).code, 0);
}

#[test]
fn outside_of_a_project_a_new_document_goes_to_the_persons_folder() {
    let d = sandbox();
    let r = folio(&d.path(), &["new", "--title", "Trip"], None);
    assert_eq!(ok(&r), d.home_dir().join("folio/trip.md").to_str().unwrap());
    assert_eq!(names(&d.path()), Vec::<String>::new());
}

#[test]
fn a_file_the_person_names_is_that_file() {
    let d = sandbox();
    mark(&d.path(), ".git");
    let work = d.path();
    // `plan.md` alone is a file here, not the default name in `.folio/`.
    assert_eq!(ok(&folio(&work, &["new", "plan.md", "-"], Some(BODY))), "plan.md");
    assert!(read(&work.join("plan.md")).ends_with(BODY));
    assert_eq!(
        ok(&folio(&work, &["new", "docs/a.md", "## A {#a}\n\nx"], None)),
        "docs/a.md"
    );
    let full = work.join("docs/b.md");
    let full = full.to_str().unwrap();
    assert_eq!(
        ok(&folio(&work, &["new", full, "--stdin", "--title", "B"], Some(BODY))),
        full
    );
    assert!(!work.join(".folio").exists());

    let before = tree(&work);
    let r = folio(&work, &["new", "plan.md", "## Z {#z}\n\nz"], None);
    assert_eq!(r.code, 4, "{}", r.err);
    for bad in [&["new", "--force"][..], &["new", "-"], &["new", "c.md", "x", "--stdin"]] {
        assert_eq!(folio(&work, bad, Some("x")).code, 2, "{bad:?}");
    }
    let broken = "## A {#a}\n\nx\n\n## A {#a}\n\ny\n";
    assert_eq!(folio(&work, &["new", "--stdin"], Some(broken)).code, 7);
    assert!(tree(&work) == before, "a refused command wrote something");
    ok(&folio(&work, &["new", "plan.md", "--force", "## Z {#z}\n\nz"], None));
    assert!(read(&work.join("plan.md")).ends_with("## Z {#z}\n\nz\n"));
}

#[test]
fn many_new_documents_of_one_title_at_once_each_get_a_file() {
    let d = sandbox();
    mark(&d.path(), ".jj");
    let start = |n: usize| {
        command(&d.path())
            .args([
                "new",
                "--title",
                "Plan",
                &format!("--as={}", ["person", "agent"][n % 2]),
                "--stdin",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap()
    };
    // All of them run before any gets its body.
    let mut all: Vec<_> = (0..6).map(start).collect();
    for (n, c) in all.iter_mut().enumerate() {
        use std::io::Write;
        let mut to = c.stdin.take().unwrap();
        write!(to, "## N {{#n}}\n\nbody {n}\n").unwrap();
    }
    let mut paths = Vec::new();
    for (n, c) in all.into_iter().enumerate() {
        let out = c.wait_with_output().unwrap();
        assert!(out.status.success());
        let path = PathBuf::from(String::from_utf8(out.stdout).unwrap().trim_end());
        assert!(read(&path).ends_with(&format!("body {n}\n")), "{}", path.display());
        paths.push(path);
    }
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), 6);
    // Six writers at the same time lost none in the list either.
    let list = folio(&d.path(), &["list", "--json"], None);
    let list: serde_json::Value = serde_json::from_str(ok(&list)).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 6);
}

#[test]
fn a_deleted_document_keeps_its_name_and_history_from_a_new_one() {
    let d = sandbox();
    let first = folio(&d.path(), &["new", "--stdin"], Some(BODY));
    let first = ok(&first);
    ok(&folio(&d.path(), &["ask", first, "goal", "why?"], None));
    std::fs::remove_file(first).unwrap();
    let second = folio(&d.path(), &["new", "--stdin"], Some(BODY));
    assert!(ok(&second).ends_with("folio/plan-2.md"), "{}", second.out);
    let r = folio(&d.path(), &["wait", ok(&second), "--timeout", "0"], None);
    assert_eq!(ok(&r), "cursor 0", "the events of another document");
}

/// Everything a document goes through, in a project that never heard of folio.
#[rstest]
fn a_project_gets_the_document_and_nothing_else(#[values(false, true)] ignores: bool) {
    let d = sandbox();
    let work = d.path();
    mark(&work, ".git");
    std::fs::write(work.join(".git/index"), "index").unwrap();
    if ignores {
        std::fs::write(work.join(".gitignore"), "/target\r\n# no newline").unwrap();
    }
    let before = tree(&work);
    let r = folio(&work, &["new", "--title", "Notes", "--stdin"], Some(BODY));
    let file = ok(&r).to_string();
    let same = |step: &str| {
        let mut now = tree(&work);
        now.retain(|(n, _)| n != ".folio" && n != ".folio/notes.md");
        assert!(now == before, "after {step}: {:?}", names(&work));
    };
    same("new");
    #[cfg(feature = "window")]
    {
        use folio_ui::Host;
        let h = folio::window::FileHost::new(&d.doc(".folio/notes.md"));
        h.watch(std::sync::Arc::new(|| ()));
        h.snapshot();
        same("open");
    }
    let mut review = command(&work)
        .args(["review", &file, "--no-window"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let asks: Vec<_> = (0..5)
        .map(|n| {
            command(&work)
                .args(["ask", &file, "goal", &format!("{n}?")])
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut a in asks {
        assert!(a.wait().unwrap().success());
    }
    same("writers at the same time");
    ok(&folio(&work, &["wait", &file, "--timeout", "0"], None));
    // A plain editor and folio change one block: a conflict.
    let doc = d.doc(".folio/notes.md");
    std::fs::write(&doc, read(&doc).replace("Keep notes.", "By hand.")).unwrap();
    let edit = Op::person(Kind::Edit {
        block: "goal".into(),
        base: None,
        text: "In the window.".into(),
    });
    let e = host::apply(&doc, edit, host::now()).unwrap_err();
    let HostError::Clash { kept, .. } = &e else {
        panic!("{e}")
    };
    assert!(kept.starts_with(d.home().state()) && read(kept).contains("In the window."));
    same("a conflict");
    // The agent's edit: a change the person has not read, and versions of the block.
    let now = host::document(&doc).unwrap();
    let base = now.block("goal").unwrap().content_version().to_string();
    let edit = ["revise", &file, "goal", "--base", &base, "By the agent."];
    ok(&folio(&work, &edit, None));
    assert_eq!(changes::list(&doc).unwrap().len(), 1);
    assert!(history::of_block(&doc, "goal", host::now()).versions.len() > 1);
    same("an edit of the agent");
    ok(&folio(&work, &["pick", &file, "store", "a", "--as", "person"], None));
    ok(&folio(&work, &["done", &file], None));
    assert!(review.wait().unwrap().success());
    same("review");
    assert_eq!(events::of(&doc).len(), 7, "five questions, a choice, done");
    // The person says where the tasks go; nothing is created.
    let file = "tasks.md".into();
    Desk::installed(&doc, &Env::new())
        .choose(&Destination::Markdown { file })
        .unwrap();
    same("the tasks");
    let own = names(doc.state());
    for s in Service::ALL.into_iter().filter(|s| *s != Service::Unfinished) {
        assert!(own.iter().any(|n| n == s.name()), "no {} in {own:?}", s.name());
    }
}

#[rstest]
#[case::mac(Platform::Mac, None, "Library/Application Support/folio")]
#[case::mac_ignores_xdg(Platform::Mac, Some("state"), "Library/Application Support/folio")]
#[case::linux(Platform::Unix, None, ".local/state/folio")]
#[case::linux_xdg(Platform::Unix, Some("state"), "state/folio")]
fn folios_own_folder_follows_the_rules_of_the_system(
    #[case] platform: Platform,
    #[case] xdg: Option<&str>,
    #[case] want: &str,
) {
    let d = sandbox();
    let dir = d.home_dir();
    let xdg = xdg.map(|x| dir.join(x));
    let home = Home::new(&dir, xdg.as_deref(), platform).unwrap();
    assert_eq!(home.state(), dir.join(want));
    let relative = Home::new(&dir, Some(Path::new("state")), Platform::Unix).unwrap();
    assert_eq!(
        relative.state(),
        dir.join(".local/state/folio"),
        "a relative XDG path counts for nothing"
    );
    assert!(Home::new(Path::new("home"), None, platform).is_err());
}

#[test]
fn an_own_folder_in_a_repository_is_passed_over_or_refused_before_any_write() {
    let d = sandbox();
    let (dir, repo) = (d.home_dir(), d.path());
    mark(&repo, "file");
    let state = |xdg: &Path| {
        Home::new(&dir, Some(xdg), Platform::Unix)
            .unwrap()
            .state()
            .to_path_buf()
    };
    assert_eq!(state(&repo.join("state")), dir.join(".local/state/folio"));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&repo, dir.join("link")).unwrap();
        assert_eq!(
            state(&dir.join("link/state")),
            dir.join(".local/state/folio"),
            "by a link"
        );
    }
    // The home itself is a repository: the person has to say where.
    mark(&dir, ".git");
    let before = (tree(&repo), tree(&dir));
    for platform in [Platform::Mac, Platform::Unix] {
        let e = Home::new(&dir, None, platform).unwrap_err();
        assert!(e.to_string().contains("XDG_STATE_HOME"), "{e}");
    }
    for args in [&["new", "plan.md"][..], &["new", "--title", "X"], &["list"]] {
        let r = folio(&repo, args, None);
        assert_eq!((r.code, r.out.as_str()), (4, ""), "{args:?}: {}", r.err);
    }
    assert!((tree(&repo), tree(&dir)) == before, "something was written");
    let safe = dir.parent().unwrap().join("safe");
    let r = folio_env(&repo, &["new", "plan.md"], None, &[("XDG_STATE_HOME", Some(&safe))]);
    ok(&r);
    assert!(safe.join("folio/catalog.json").exists());
}

#[test]
fn a_git_folder_with_no_head_is_no_repository() {
    let d = sandbox();
    let dir = d.home_dir();
    mkdir(&dir.join(".git"));
    std::fs::write(dir.join(".git/gitconfig.work"), "[user]\n").unwrap();
    for platform in [Platform::Mac, Platform::Unix] {
        let home = Home::new(&dir, None, platform).unwrap();
        assert!(home.state().starts_with(&dir), "{platform:?}");
    }
    let deep = dir.join("notes/deep");
    mkdir(&deep);
    let r = folio(&deep, &["new", "--title", "Trip"], None);
    assert_eq!(ok(&r), dir.join("folio/trip.md").to_str().unwrap());
}

#[test]
fn with_no_home_nothing_goes_to_the_current_folder() {
    let d = sandbox();
    for args in [&["new", "plan.md"][..], &["new"], &["list"], &[]] {
        let r = folio_env(&d.path(), args, None, &[("HOME", None)]);
        assert_eq!((r.code, r.out.as_str()), (2, ""), "{args:?}: {}", r.err);
    }
    assert_eq!(names(&d.path()), Vec::<String>::new());
    // Reading needs no home; the document is only not in the list.
    std::fs::write(d.path().join("a.md"), "---\nfolio: 1\n---\n\n## A {#a}\n\nx\n").unwrap();
    let r = folio_env(&d.path(), &["show", "a.md"], None, &[("HOME", None)]);
    assert!(r.code == 0 && r.err.contains("not in the list"), "{}", r.err);
}

#[test]
fn documents_of_one_name_share_nothing() {
    let d = sandbox();
    let files = ["a/plan.md", "b/plan.md", "a/plan.markdown", "a/plan"];
    for f in files {
        ok(&folio(&d.path(), &["new", f, "--stdin"], Some(BODY)));
    }
    ok(&folio(&d.path(), &["ask", "a/plan.md", "goal", "why?"], None));
    ok(&folio(&d.path(), &["working", "a/plan.md", "--to", "t0001.1"], None));
    let count = |f: &str| events::of(&d.doc(f)).len();
    assert_eq!(files.map(count), [1, 0, 0, 0]);
    assert!(!Paths::of(&d.doc("b/plan.md")).status().exists());
    // One file by two paths is one document.
    ok(&folio(
        &d.path().join("b"),
        &["ask", "../a/../a/plan.md", "goal", "and?"],
        None,
    ));
    assert_eq!(files.map(count), [2, 0, 0, 0]);
}

#[cfg(unix)]
#[test]
fn folios_own_folder_is_for_the_person_alone() {
    use std::os::unix::fs::PermissionsExt;
    let d: Sandbox = sandbox();
    ok(&folio(&d.path(), &["new", "plan.md"], None));
    let mode = std::fs::metadata(d.home().state()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}
