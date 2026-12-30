//! The list of documents (SPEC §4, §7): `folio list`, its JSON and the window's list show the
//! same rows; what comes into the list, in which order, and what takes a document out. The
//! listener's time is the test's.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use clap::Parser;
use common::{Sandbox, folio, sandbox};
use folio::cli::Cli;
use folio::commands::list::line;
use folio::host::catalog::{self, Group, Lister, Row, local_time};
use folio::host::{self, DocFile, Reader};
use folio_core::{Kind, MessageKind, Op};
use rstest::rstest;
use serde_json::Value;

const DAY: i64 = 86_400;
/// A morning some time ago.
const T: i64 = 1_700_000_000;

fn decisions(n: usize) -> String {
    let one = |i| format!("## D {{#d{i} .decision waits=scope}}\n\nWhich?\n\n- [ ] a) One\n- [ ] b) Two\n- own:\n\n");
    (0..n).map(one).collect()
}

/// Makes a document with waiting decisions, changed last at `modified`.
fn make(d: &Sandbox, file: &str, title: Option<&str>, waiting: usize, modified: i64) -> DocFile {
    let mut args = vec!["new", file, "--stdin"];
    if let Some(t) = title {
        args.extend(["--title", t]);
    }
    let body = format!("## Goal {{#goal}}\n\nKeep notes.\n\n{}", decisions(waiting));
    let r = folio(&d.path(), &args, Some(&body));
    assert_eq!(r.code, 0, "{}", r.err);
    touch(&d.path().join(file), modified);
    d.doc(file)
}

fn touch(file: &Path, at: i64) {
    let f = std::fs::File::options().write(true).open(file).unwrap();
    f.set_modified(UNIX_EPOCH + Duration::from_secs(at as u64)).unwrap();
}

fn person(doc: &DocFile, kind: Kind) {
    host::apply(doc, Op::person(kind), T).unwrap();
}

fn rows(d: &Sandbox, group: Group, search: &str, now: i64) -> Vec<Row> {
    Lister::new(&d.home(), Some(&d.path()))
        .rows(group, search, now)
        .unwrap()
}

fn titles(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|r| r.title.as_str()).collect()
}

fn one(d: &Sandbox, now: i64) -> Row {
    let mut all = rows(d, Group::Recent, "", now);
    assert_eq!(all.len(), 1, "{all:#?}");
    all.remove(0)
}

fn json(d: &Sandbox, args: &[&str]) -> Value {
    let r = folio(&d.path(), &[&["list", "--json"], args].concat(), None);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    serde_json::from_str(&r.out).unwrap()
}

/// Four documents: two unfinished, one done, one with no title; opened in the order they
/// were made, changed in another.
fn library() -> Sandbox {
    let d = sandbox();
    make(&d, "a.md", Some("Перенос ДАННЫХ"), 2, T);
    let done = make(&d, "b.md", Some("Offline mode"), 0, T);
    person(&done, Kind::Done { at: T });
    touch(&done, T + 3 * DAY);
    make(&d, "docs/unnamed.md", None, 0, T + 2 * DAY);
    make(&d, "c.md", Some("Данные и режим offline"), 1, T + DAY);
    // Opened again: not the last one made is the first of the recent.
    catalog::used(&d.doc("a.md"), Some(host::now() + 5)).unwrap();
    d
}

#[rstest]
#[case::open("open", "", &["unnamed.md", "Данные и режим offline", "Перенос ДАННЫХ"])]
#[case::recent("recent", "", &["Перенос ДАННЫХ", "Данные и режим offline", "unnamed.md", "Offline mode"])]
#[case::done("done", "", &["Offline mode"])]
#[case::cyrillic("open", "данны", &["Данные и режим offline", "Перенос ДАННЫХ"])]
#[case::cyrillic_upper("recent", "ДАНН", &["Перенос ДАННЫХ", "Данные и режим offline"])]
#[case::latin("recent", " OFFLINE ", &["Данные и режим offline", "Offline mode"])]
#[case::a_file_name("recent", "unnamed", &["unnamed.md"])]
#[case::nothing("done", "данные", &[])]
fn the_command_its_json_and_the_window_show_the_same(#[case] group: &str, #[case] search: &str, #[case] want: &[&str]) {
    let d = library();
    let args = ["--group", group, "--search", search];
    let json = json(&d, &args);
    let json = json.as_array().unwrap();
    let got: Vec<&str> = json.iter().map(|r| r["title"].as_str().unwrap()).collect();
    assert_eq!(got, want);

    let r = folio(&d.path(), &[&["list"], &args[..]].concat(), None);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(r.out.lines().count(), want.len());
    assert_eq!(r.err.is_empty(), !want.is_empty(), "an empty list says so: {}", r.err);
    for (l, v) in r.out.lines().zip(json) {
        let at = local_time(v["modified"].as_i64().unwrap());
        let waiting = format!("waiting {} ", v["waiting"]);
        let state = if v["done"] == true { "done" } else { "open" };
        for part in [v["title"].as_str().unwrap(), v["path"].as_str().unwrap(), &at, &waiting] {
            assert!(l.contains(part), "no `{part}` in `{l}`");
        }
        assert!(l.starts_with(state) && !l.contains("listening"), "{l}");
        assert!(Path::new(v["path"].as_str().unwrap()).is_absolute());
    }

    #[cfg(feature = "window")]
    {
        let mut w = window::list(&d);
        w.show(window::group(group));
        w.find(search);
        assert_eq!(w.rows.len(), json.len());
        for (row, v) in w.rows.iter().zip(json) {
            assert_eq!(row.title, v["title"].as_str().unwrap());
            assert_eq!(row.path, Path::new(v["path"].as_str().unwrap()));
            assert_eq!(row.changed, local_time(v["modified"].as_i64().unwrap()));
            assert_eq!(
                (row.waiting as u64, row.done),
                (v["waiting"].as_u64().unwrap(), v["done"] == true)
            );
            assert_eq!((row.listening, row.missing, &row.problem), (false, false, &None));
        }
    }
}

#[test]
fn folio_alone_opens_the_list_with_the_unfinished_ones() {
    assert!(Cli::try_parse_from(["folio"]).unwrap().command.is_none());
    let d = library();
    #[cfg(feature = "window")]
    {
        let w = window::list(&d);
        let first: Vec<&str> = w.rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(first, titles(&rows(&d, Group::Open, "", T)));
    }
    #[cfg(not(feature = "window"))]
    {
        let r = folio(&d.path(), &[], None);
        assert_eq!(
            (r.code, r.out),
            (0, folio(&d.path(), &["list", "--group", "open"], None).out)
        );
        assert_eq!(rows(&d, Group::Open, "", T).len(), 3);
    }
    let bare = json(&d, &[]);
    assert_eq!(
        bare,
        json(&d, &["--group", "recent"]),
        "`folio list` alone is the recent ones"
    );
}

#[test]
fn an_empty_list_is_an_empty_array() {
    let d = sandbox();
    assert_eq!(json(&d, &[]), serde_json::json!([]));
    let r = folio(&d.path(), &["list"], None);
    assert!(r.out.is_empty() && r.err.contains("folio new"), "{}", r.err);
    let r = folio(&d.path(), &["list", "--search", "нет"], None);
    assert!(r.err.contains("\"нет\""), "{}", r.err);
}

#[test]
fn documents_beside_come_in_when_the_project_is_used() {
    let d = sandbox();
    let work = d.path();
    let doc = |title: &str| format!("---\nfolio: 1\ntitle: {title}\n---\n\n## A {{#a}}\n\nx\n");
    for dir in [".git", ".folio/deeper", "docs", "src"] {
        std::fs::create_dir_all(work.join(dir)).unwrap();
    }
    std::fs::create_dir_all(d.home_dir().join("folio")).unwrap();
    std::fs::write(work.join(".folio/one.md"), doc("One")).unwrap();
    std::fs::write(d.home_dir().join("folio/mine.md"), doc("Mine")).unwrap();
    // Not documents, or not where new ones go: nobody searches the disk.
    std::fs::write(work.join(".folio/readme.md"), "# Notes\n").unwrap();
    std::fs::write(work.join(".folio/one.conflict-20260101T000000Z.md"), doc("Copy")).unwrap();
    std::fs::write(work.join(".folio/deeper/two.md"), doc("Deeper")).unwrap();
    std::fs::write(work.join("docs/old.md"), doc("Old")).unwrap();

    let sorted = |v: Value| {
        let mut t: Vec<String> = v
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["title"].as_str().unwrap().into())
            .collect();
        t.sort();
        t
    };
    let from = |dir: PathBuf| {
        let r = folio(&dir, &["list", "--json"], None);
        sorted(serde_json::from_str(&r.out).unwrap())
    };
    assert_eq!(from(d.home_dir()), ["Mine"], "outside of the project");
    assert_eq!(from(work.join("src")), ["Mine", "One"]);
    assert_eq!(folio(&work, &["show", "docs/old.md"], None).code, 0);
    assert_eq!(
        from(d.home_dir()),
        ["Mine", "Old", "One"],
        "an old place is remembered at its first use"
    );

    // Any command on a document of a project finds the others there.
    let e = sandbox();
    std::fs::create_dir_all(e.path().join(".jj")).unwrap();
    std::fs::create_dir_all(e.path().join(".folio")).unwrap();
    std::fs::write(e.path().join(".folio/one.md"), doc("One")).unwrap();
    std::fs::write(e.path().join("here.md"), doc("Here")).unwrap();
    assert_eq!(folio(&e.path(), &["pending", "here.md"], None).code, 0);
    let r = folio(&e.home_dir(), &["list", "--json"], None);
    assert_eq!(sorted(serde_json::from_str(&r.out).unwrap()), ["Here", "One"]);
    // A new file while the list is open.
    let mut open = Lister::new(&e.home(), Some(&e.path()));
    assert_eq!(open.rows(Group::Recent, "", T).unwrap().len(), 2);
    std::fs::write(e.path().join(".folio/late.md"), doc("Late")).unwrap();
    assert_eq!(titles(&open.rows(Group::Recent, "late", T).unwrap()), ["Late"]);
}

#[rstest]
#[case(&["show", "p.md"], true)]
#[case(&["check", "p.md"], true)]
#[case(&["result", "p.md"], true)]
#[case(&["ask", "p.md", "goal", "why?"], true)]
#[case(&["wait", "p.md", "--timeout", "0"], true)]
#[case(&["fmt", "plain.md"], true)]
#[case(&["fmt", "p.md"], true)]
#[case(&["fmt", "plain.md", "--dry-run"], false)]
#[case(&["show", "plain.md"], true)]
#[case(&["show", "gone.md"], false)]
#[case(&["revise", "p.md", "goal", "--base", "0", "x"], false)]
fn a_document_comes_into_the_list_when_a_command_worked(#[case] args: &[&str], #[case] listed: bool) {
    let d = sandbox();
    std::fs::write(d.path().join("p.md"), "---\nfolio: 1\n---\n\n## G {#goal}\n\nx\n").unwrap();
    std::fs::write(d.path().join("plain.md"), "# Plain\n").unwrap();
    for _ in 0..2 {
        folio(&d.path(), args, None);
        folio(&d.path(), &[&[args[0], "../work/p.md"], &args[2..]].concat(), None);
    }
    let all = rows(&d, Group::Recent, args[1], T);
    assert_eq!(all.len(), usize::from(listed), "{all:#?}");
}

#[test]
fn only_opening_moves_a_document_up() {
    let d = sandbox();
    let first = make(&d, "first.md", Some("First"), 1, T);
    make(&d, "second.md", Some("Second"), 0, T);
    let order = || titles(&rows(&d, Group::Recent, "", T)).join(" ");
    let opened = || {
        rows(&d, Group::Recent, "", T)
            .into_iter()
            .map(|r| r.opened)
            .collect::<Vec<_>>()
    };
    let (before, was) = (order(), opened());
    assert_eq!(before, "Second First");
    // A reader, the agent's status, a look and a question: nobody opened it.
    let mut r = Reader::stream(&first, None);
    r.poll(host::now()).unwrap();
    for args in [
        &["ask", "first.md", "goal", "why?"][..],
        &["wait", "first.md", "--timeout", "0"],
        &["working", "first.md", "--to", "t0001.1"],
        &["show", "first.md"],
        &["pick", "first.md", "d0", "a", "--as", "person"],
        &["done", "first.md"],
        &["review", "first.md", "--no-window"],
    ] {
        assert_eq!(folio(&d.path(), args, None).code, 0, "{args:?}");
    }
    assert_eq!((order(), opened()), (before, was));
    catalog::used(&first, Some(host::now() + 1)).unwrap();
    assert_eq!(order(), "First Second");
    catalog::used(&d.doc("second.md"), Some(host::now() + 1)).unwrap();
    assert_eq!(
        order(),
        "Second First",
        "in the same second the last one opened is first"
    );
}

#[test]
fn the_list_follows_done_the_decisions_and_an_editor() {
    let d = sandbox();
    let doc = make(&d, "p.md", Some("Plan"), 2, T);
    let mut open = Lister::new(&d.home(), None);
    let mut see = |g| {
        let r = open.rows(g, "", T).unwrap();
        r.first().map(|r| (r.title.clone(), r.waiting, r.modified.unwrap()))
    };
    assert_eq!(see(Group::Open), Some(("Plan".into(), 2, T)));
    for i in 0..2 {
        let block = format!("d{i}");
        person(
            &doc,
            Kind::Pick {
                block,
                option: 0,
                base: None,
            },
        );
        touch(&doc, T + 1 + i);
    }
    assert_eq!(see(Group::Open), Some(("Plan".into(), 0, T + 2)));
    person(&doc, Kind::Done { at: T });
    assert_eq!(see(Group::Open), None);
    assert_eq!(see(Group::Done).unwrap().0, "Plan");
    person(&doc, Kind::Reopen);
    assert_eq!(see(Group::Done), None);
    // A plain editor: another title, one more decision.
    let text = std::fs::read_to_string(&doc)
        .unwrap()
        .replace("title: Plan", "title: План");
    std::fs::write(&doc, format!("{text}\n{}", decisions(1).replace("#d0", "#more"))).unwrap();
    touch(&doc, T + 9);
    assert_eq!(see(Group::Open), Some(("План".into(), 1, T + 9)));
}

#[test]
fn the_listener_is_shown_while_its_heartbeat_counts() {
    let d = sandbox();
    let doc = make(&d, "p.md", Some("Plan"), 0, T);
    let listening = |now: i64| one(&d, now).listening;
    assert!(!listening(T));
    let mut r = Reader::stream(&doc, None);
    r.poll(T).unwrap();
    let row = one(&d, T + 119);
    assert!(row.listening && line(&row).contains("  listening  "), "{}", line(&row));
    assert!(!listening(T + 120), "two minutes with no heartbeat");
    r.poll(T + 200).unwrap();
    assert!(listening(T + 201));
    r.stop(T + 202).unwrap();
    assert!(!listening(T + 202), "it stopped in order");
    #[cfg(feature = "window")]
    {
        // The window sees it by its clock alone, with no write.
        r.poll(window::NOW).unwrap();
        let w = window::list(&d);
        assert!(w.rows[0].listening);
    }
}

#[test]
fn a_document_that_is_gone_stays_until_it_is_forgotten() {
    let d = sandbox();
    let doc = make(&d, "p.md", Some("Plan"), 1, T);
    make(&d, "q.md", Some("Other"), 0, T);
    person(
        &doc,
        Kind::Ask {
            thread: None,
            block: "goal".into(),
            range: None,
            text: "why?".into(),
            kind: MessageKind::Question,
        },
    );
    touch(&doc, T + 5);
    json(&d, &[]);
    let state = common::tree(doc.state());
    let moved = d.path().join("moved.md");
    std::fs::rename(&doc, &moved).unwrap();
    let v = json(&d, &["--group", "open", "--search", "plan"]);
    let want = (&Value::from("Plan"), &Value::from(true), &Value::from(T + 5));
    assert_eq!((&v[0]["title"], &v[0]["missing"], &v[0]["modified"]), want);
    assert_eq!(v[0]["path"], doc.to_str().unwrap());
    let text = folio(&d.path(), &["list", "--search", "plan"], None).out;
    assert!(text.starts_with("missing"), "{text}");

    let bytes = std::fs::read(&moved).unwrap();
    #[cfg(feature = "window")]
    {
        let mut w = window::list(&d);
        assert!(w.rows.iter().any(|r| r.missing));
        w.forget(&doc);
        assert_eq!((w.rows.len(), &w.refused), (1, &None));
    }
    #[cfg(not(feature = "window"))]
    catalog::forget(&d.home(), &doc).unwrap();
    assert_eq!(titles(&rows(&d, Group::Recent, "", T)), ["Other"]);
    assert!(std::fs::read(&moved).unwrap() == bytes);
    assert!(common::tree(doc.state()) == state, "the history went too");
    // Back at its place it is a document as any other, with its history.
    std::fs::rename(&moved, &doc).unwrap();
    assert_eq!(folio(&d.path(), &["show", "p.md"], None).code, 0);
    assert!(rows(&d, Group::Recent, "plan", T).iter().all(|r| !r.missing));
    assert_eq!(host::events_since(&doc, None).1, 1);
}

#[test]
fn a_document_that_does_not_read_hides_no_other() {
    let d = sandbox();
    for (f, t) in [("a.md", "A"), ("b.md", "B"), ("c.md", "C"), ("d.md", "D")] {
        make(&d, f, Some(t), 0, T);
    }
    let twice = "---\nfolio: 1\ntitle: B\n---\n\n## X {#x}\n\n1\n\n## X {#x}\n\n2\n";
    std::fs::write(d.path().join("b.md"), twice).unwrap();
    std::fs::write(d.path().join("c.md"), "---\nfolio: 2\n---\n\n# Of a newer folio\n").unwrap();
    std::fs::write(d.path().join("d.md"), b"---\nfolio: 1\n---\n\xff\xfe\n").unwrap();
    let v = json(&d, &["--group", "open"]);
    let problem = |t: &str| {
        let r = v.as_array().unwrap().iter().find(|r| r["title"] == t);
        r.unwrap_or_else(|| panic!("no {t}: {v:#}"))["problem"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    assert_eq!(problem("A"), "");
    assert!(problem("B").contains("has errors"), "{}", problem("B"));
    assert!(problem("C").contains("not a folio file"), "{}", problem("C"));
    assert!(problem("D").contains("UTF-8"), "{}", problem("D"));
    assert_eq!(folio(&d.path(), &["list"], None).out.matches("problem: ").count(), 3);
}

#[cfg(unix)]
#[test]
fn a_document_the_person_may_not_read_hides_no_other() {
    use std::os::unix::fs::PermissionsExt;
    let d = sandbox();
    make(&d, "shut/a.md", Some("A"), 0, T);
    make(&d, "b.md", Some("B"), 0, T);
    json(&d, &[]);
    let set = |mode| std::fs::set_permissions(d.path().join("shut"), std::fs::Permissions::from_mode(mode)).unwrap();
    set(0o000);
    let shut = std::fs::read_dir(d.path().join("shut")).is_err();
    let all = rows(&d, Group::Recent, "", T);
    set(0o755);
    assert_eq!(titles(&all), ["B", "A"]);
    // Nothing is shut for root.
    if shut {
        assert!(!all[1].missing && all[1].problem.is_some(), "{all:#?}");
    }
}

#[cfg(feature = "window")]
mod window {
    use std::ffi::OsString;
    use std::sync::{Arc, Mutex};

    use folio::cli::{Command, LookArgs};
    use folio::completion::{Panels, open_again};
    use folio::list_window::ListHost;
    use folio::notifications::Router;
    use folio::notifications::registry::Registry;
    use folio::window::FileHost;
    use folio_ui::{DocumentGroup, Host, List, Options, Window};
    use rune::el::Shell;
    use rune::{App, Env, Runtime};

    use super::*;

    pub const NOW: i64 = T + 1_000;

    fn clock() -> i64 {
        NOW
    }

    pub fn group(name: &str) -> DocumentGroup {
        match name {
            "open" => DocumentGroup::Open,
            "done" => DocumentGroup::Done,
            _ => DocumentGroup::Recent,
        }
    }

    fn host(d: &Sandbox) -> (ListHost, Arc<Mutex<Vec<PathBuf>>>) {
        let opened: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let to = opened.clone();
        let open = move |p: &Path| {
            to.lock().unwrap().push(p.to_path_buf());
            Ok(())
        };
        let h = ListHost::new(&d.home(), Some(&d.path())).with_opener(Arc::new(open), clock);
        (h, opened)
    }

    /// The list's window as `folio` opens it.
    pub fn list(d: &Sandbox) -> List {
        List::with_clock(host(d).0, Options::default(), clock)
    }

    /// A press on `key`, long enough after the page changed.
    fn press(rt: &mut Runtime<Window>, key: &str) {
        (0..2).for_each(|_| _ = rt.frame(2.0));
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        (0..2).for_each(|_| _ = rt.frame(2.0));
    }

    fn document(host: FileHost) -> Runtime<Window> {
        App::new(folio_ui::spec())
            .init(move || Window::with_clock(host, Options::default(), clock))
            .headless_runtime((900.0, 800.0), Env::new(false, 1.0))
    }

    #[test]
    fn a_document_closed_by_done_opens_again_in_one_window() {
        let d = sandbox();
        let doc = make(&d, "a.md", Some("Tea for guests"), 0, T);
        let done = || host::read(&doc).unwrap().doc.done();
        let started: Arc<Mutex<Vec<Vec<OsString>>>> = Arc::default();
        let to = started.clone();
        let start = move |args: &[OsString]| {
            to.lock().unwrap().push(args.to_vec());
            Ok(())
        };
        let look = LookArgs {
            size: Some(17),
            ..LookArgs::default()
        };
        let desk = Arc::new(Panels::new(&doc, &look, Arc::new(start)));
        let mut w = document(FileHost::new(&doc).with_completion(Some(desk)));
        press(&mut w, "done");
        assert!(done() && w.take_shell_request() == Some(Shell::Close));

        // The panel is a folio of its own with the same look, and the document's words are not in it.
        let args = started.lock().unwrap().remove(0);
        let cli = Cli::try_parse_from([&["folio".into()], &args[..]].concat()).unwrap();
        let Some(Command::Open {
            file,
            look: got,
            completed: true,
            ..
        }) = cli.command
        else {
            panic!("{args:?}")
        };
        assert_eq!((file.as_path(), got), (&*doc, look));

        // From the list it opens to read: it stays done, and its window stays.
        let (list, opened) = host(&d);
        list.open_document(&doc).unwrap();
        assert_eq!(opened.lock().unwrap().as_slice(), &[doc.to_path_buf()]);
        let mut w = document(FileHost::new(&doc));
        (0..3).for_each(|_| _ = w.frame(2.0));
        assert!(done() && w.find("reopen").is_some() && w.take_shell_request().is_none());

        // With a window open, the list and the panel open no second one.
        let registry = Registry::of(&d.home());
        let slot = registry.enter(&doc).unwrap();
        let shown = list.open_document(&doc);
        assert_eq!(shown.is_ok(), cfg!(target_os = "macos"), "{shown:?}");
        let to = opened.clone();
        let open = move |p: &Path| {
            to.lock().unwrap().push(p.to_path_buf());
            Ok(())
        };
        let router = Router::new(&d.home(), Arc::new(open), clock);
        open_again(&doc, &router, NOW).unwrap();
        assert!(!done() && opened.lock().unwrap().len() == 1);
        assert!(
            registry.take(&doc, slot.name(), NOW).is_some(),
            "the open one comes to the front"
        );
        // Pressed again after its window went: only the window is left to open.
        drop(slot);
        open_again(&doc, &router, NOW).unwrap();
        assert!(!done() && opened.lock().unwrap().len() == 2);
        std::fs::remove_file(&*doc).unwrap();
        assert!(open_again(&doc, &router, NOW).is_err());
    }

    #[test]
    fn a_chosen_document_opens_and_one_that_does_not_read_says_why() {
        let d = library();
        let (host, opened) = host(&d);
        let mut w = List::with_clock(host, Options::default(), clock);
        let path = w.rows[1].path.clone();
        w.open(&path);
        assert_eq!((opened.lock().unwrap().as_slice(), &w.refused), (&[path][..], &None));
        std::fs::write(d.path().join("c.md"), "---\nfolio: 2\n---\n").unwrap();
        let bad = d.path().join("c.md");
        w.open(&bad);
        assert_eq!(opened.lock().unwrap().len(), 1);
        let (at, why) = w.refused.clone().unwrap();
        assert!(at == bad && why.contains("not a folio file"), "{why}");
        assert_eq!(w.rows.len(), 3, "the others went");
    }
}
