//! The list's window over a host with a list, by its rendered controls; and a host as CM's,
//! which gives nothing new, in the document's window: the same controls, the same actions.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use folio_core::{Changes, Document, Error, Kind, Op, Policy, apply};
use folio_ui::{DocumentGroup, DocumentRow, Host, Lang, List, MemoryHost, Notify, Options, Snapshot, Window, sample};
use rstest::rstest;
use rune::{App, Env, Key, KeyEvent, Mods, Runtime};

#[derive(Default)]
struct Shelf {
    rows: Vec<DocumentRow>,
    opened: Vec<PathBuf>,
    asked: Vec<(DocumentGroup, String)>,
    refuse: Option<String>,
    broken: Option<String>,
}

/// A host with a list in memory.
#[derive(Clone, Default)]
struct ShelfHost(Arc<Mutex<Shelf>>);

impl Host for ShelfHost {
    fn snapshot(&self) -> Snapshot {
        Snapshot::default()
    }
    fn apply(&self, _: Op) -> Result<Changes, Error> {
        panic!("the list applied an op")
    }
    fn watch(&self, _: Notify) {}
    fn documents(&self, group: DocumentGroup, search: &str) -> Option<Result<Vec<DocumentRow>, String>> {
        let mut s = self.0.lock().unwrap();
        s.asked.push((group, search.to_owned()));
        if let Some(e) = &s.broken {
            return Some(Err(e.clone()));
        }
        let of_group = |r: &&DocumentRow| match group {
            DocumentGroup::Open => !r.done,
            DocumentGroup::Recent => true,
            DocumentGroup::Done => r.done,
        };
        let found = s.rows.iter().filter(of_group);
        let found = found.filter(|r| r.title.to_lowercase().contains(&search.to_lowercase()));
        Some(Ok(found.cloned().collect()))
    }
    fn open_document(&self, path: &Path) -> Result<(), String> {
        let mut s = self.0.lock().unwrap();
        match &s.refuse {
            Some(e) => Err(e.clone()),
            None => {
                s.opened.push(path.to_path_buf());
                Ok(())
            }
        }
    }
    fn forget_document(&self, path: &Path) -> Result<(), String> {
        self.0.lock().unwrap().rows.retain(|r| r.path != path);
        Ok(())
    }
}

fn row(name: &str, title: &str) -> DocumentRow {
    DocumentRow {
        path: format!("/plans/{name}.md").into(),
        title: title.into(),
        changed: "2026-01-02 10:00".into(),
        ..DocumentRow::default()
    }
}

fn shelf() -> ShelfHost {
    let host = ShelfHost::default();
    host.0.lock().unwrap().rows = vec![
        DocumentRow {
            waiting: 2,
            listening: true,
            ..row("move", "Перенос данных")
        },
        DocumentRow {
            missing: true,
            ..row("lost", "Lost plan")
        },
        DocumentRow {
            problem: Some("two blocks have one id".into()),
            ..row("odd", "Odd one")
        },
        DocumentRow {
            done: true,
            ..row("ready", "Offline mode")
        },
    ];
    host
}

const HEIGHT: f32 = 900.0;

struct Win {
    rt: Runtime<List>,
    host: ShelfHost,
    t: f64,
}

fn open(host: ShelfHost) -> Win {
    open_at(host, 820.0)
}

/// In a window this wide.
fn open_at(host: ShelfHost, width: f32) -> Win {
    let h = host.clone();
    let mut rt = App::new(folio_ui::document_list::spec())
        .init(move || List::with_clock(h, Options::default(), common::clock))
        .headless_runtime((width, HEIGHT), Env::new(true, 1.0));
    rt.frame(0.0);
    let mut w = Win { rt, host, t: 0.0 };
    w.settle();
    w
}

impl Win {
    fn settle(&mut self) {
        self.t += 2.0;
        self.rt.frame(self.t);
    }
    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }
    fn press(&mut self, key: &str) {
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
        self.settle();
    }
    fn key(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.settle();
        self.settle();
    }
    fn titles(&self) -> Vec<&str> {
        self.rt.state.rows.iter().map(|r| r.title.as_str()).collect()
    }
}

#[test]
fn the_list_opens_with_the_unfinished_and_shows_each_part_of_a_row() {
    let mut w = open(shelf());
    assert_eq!(w.titles(), ["Перенос данных", "Lost plan", "Odd one"]);
    for key in [
        "title-0",
        "path-0",
        "changed-0",
        "waiting-0",
        "agent-0",
        "missing-1",
        "forget-1",
        "path-1",
        "problem-2",
        "document-2",
    ] {
        assert!(w.has(key), "no `{key}`");
    }
    for key in [
        "missing-0",
        "forget-0",
        "problem-0",
        "waiting-1",
        "forget-2",
        "document-3",
        "list-empty",
    ] {
        assert!(!w.has(key), "`{key}` is there");
    }
    w.press("list_done");
    assert_eq!(w.titles(), ["Offline mode"]);
    w.press("list_recent");
    assert_eq!(w.titles().len(), 4);
    assert!(w.has("done-3") && !w.has("done-0"));
    w.press("list_open");
    assert_eq!(w.titles().len(), 3);
}

#[rstest]
fn the_window_is_painted_to_its_edges(#[values(480.0, 820.0, 1400.0)] width: f32) {
    let w = open_at(shelf(), width);
    let painted = w.rt.elements();
    let painted: Vec<_> = painted.iter().filter(|e| e.fill.a == 1.0).map(|e| e.rect).collect();
    let steps = |to: f32| (0..).map(|n| n as f32 * 20.0 + 1.0).take_while(move |at| *at < to);
    for (x, y) in steps(width).flat_map(|x| steps(HEIGHT).map(move |y| (x, y))) {
        let there = |[left, top, w, h]: &[f32; 4]| (*left..left + w).contains(&x) && (*top..top + h).contains(&y);
        assert!(painted.iter().any(there), "nothing at {x}, {y}");
    }
}

#[test]
fn the_person_types_a_search_and_clears_it() {
    let mut w = open(shelf());
    w.press("list-search");
    w.key(Key::Text("ДАНН".into()), Mods::default());
    assert_eq!(
        w.host.0.lock().unwrap().asked.last().unwrap(),
        &(DocumentGroup::Open, "ДАНН".into())
    );
    assert_eq!(w.titles(), ["Перенос данных"]);
    w.key(Key::Text("ы нет".into()), Mods::default());
    assert!(
        w.has("list-nothing") && !w.has("list-empty"),
        "a search with no result says so"
    );
    w.key(Key::Escape, Mods::default());
    assert_eq!(w.titles().len(), 3);
}

#[test]
fn an_empty_group_says_so_and_a_list_that_does_not_read_says_why() {
    let mut w = open(ShelfHost::default());
    for tab in ["list_open", "list_recent", "list_done"] {
        w.press(tab);
        assert!(w.has("list-empty") && !w.has("list-nothing"), "{tab}");
    }
    w.host.0.lock().unwrap().broken = Some("no access".into());
    w.press("list_open");
    assert!(w.has("list-error") && !w.has("list-empty"));
    // Three different texts, in each language.
    for lang in [Lang::Ru, Lang::En, Lang::Uk] {
        let keys = [
            "list_empty_open",
            "list_empty_recent",
            "list_empty_done",
            "list_nothing",
        ];
        let mut all = keys.map(|k| folio_ui::texts::t(lang, k)).to_vec();
        assert!(all.iter().zip(keys).all(|(t, k)| *t != k), "a text is missing: {all:?}");
        all.dedup();
        assert_eq!(all.len(), 4);
    }
}

#[test]
fn a_press_opens_a_document_and_a_refusal_stays_at_its_row() {
    let mut w = open(shelf());
    w.press("title-0");
    assert_eq!(w.host.0.lock().unwrap().opened, [Path::new("/plans/move.md")]);
    w.host.0.lock().unwrap().refuse = Some("it does not read".into());
    w.press("title-2");
    assert!(w.has("refused-2") && !w.has("refused-0"));
    w.press("title-1");
    assert_eq!(w.host.0.lock().unwrap().opened.len(), 1, "a missing document opened");
    w.press("list_recent");
    assert!(!w.has("refused-2"));
}

#[test]
fn one_press_takes_a_missing_document_off_the_list() {
    let mut w = open(shelf());
    w.press("forget-1");
    assert_eq!(w.titles(), ["Перенос данных", "Odd one"]);
    assert!(w.host.0.lock().unwrap().opened.is_empty());
}

#[test]
fn cmd_w_closes_the_list() {
    let mut w = open(shelf());
    let cmd = Mods {
        cmd: true,
        ..Mods::default()
    };
    w.key(Key::Command('w'), cmd);
    assert_eq!(w.rt.take_shell_request(), Some(rune::Shell::Close));
}

/// A host as CM has it: only what [`Host`] asks of everyone.
#[derive(Clone)]
struct CmHost {
    doc: Arc<Mutex<Document>>,
    applied: Arc<Mutex<Vec<Op>>>,
}

const CM: Policy = Policy::standalone();

impl Host for CmHost {
    fn snapshot(&self) -> Snapshot {
        let document = self.doc.lock().unwrap().clone();
        Snapshot {
            readiness: document.readiness(&CM),
            document,
            ..Snapshot::default()
        }
    }
    fn apply(&self, op: Op) -> Result<Changes, Error> {
        let mut doc = self.doc.lock().unwrap();
        let c = apply(&doc, op.clone(), &CM)?;
        *doc = c.document.clone();
        self.applied.lock().unwrap().push(op);
        Ok(c)
    }
    fn watch(&self, _: Notify) {}
}

#[test]
fn a_host_with_no_list_has_the_window_and_the_actions_it_had() {
    let host = CmHost {
        doc: Arc::new(Mutex::new(sample::document())),
        applied: Arc::default(),
    };
    assert_eq!(host.documents(DocumentGroup::Open, ""), None);
    assert!(host.open_document(Path::new("/x.md")).is_err() && host.forget_document(Path::new("/x.md")).is_err());
    let h = host.clone();
    let mut rt: Runtime<Window> = App::new(folio_ui::spec())
        .init(move || Window::with_clock(h, Options::default(), common::clock))
        .headless_runtime(common::SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(2.0);
    let keys = |rt: &Runtime<Window>| -> Vec<String> { rt.elements().iter().filter_map(|e| e.key.clone()).collect() };
    // The same page as over folio's own host in memory, control by control.
    let same = common::open(MemoryHost::new(sample::document(), CM), None, common::SIZE);
    let shown = keys(&rt);
    assert_eq!(shown, keys(&same.rt));
    assert!(!shown.iter().any(|k| k.starts_with("list") || k.starts_with("forget")));

    let mut t = 2.0;
    let mut press = |rt: &mut Runtime<Window>, key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no `{key}`"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..2 {
            t += 2.0;
            rt.frame(t);
        }
    };
    for key in ["opt-r1-1", "accept-s0001", "close_thread-t0001", "done", "reopen"] {
        press(&mut rt, key);
    }
    let kinds: Vec<String> = host
        .applied
        .lock()
        .unwrap()
        .iter()
        .map(|o| match &o.kind {
            Kind::Pick { block, option, .. } => format!("pick {block} {option}"),
            Kind::Accept { suggestion, .. } => format!("accept {suggestion}"),
            Kind::CloseThread { thread } => format!("close {thread}"),
            Kind::Done { .. } => "done".into(),
            Kind::Reopen => "reopen".into(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(kinds, ["pick r1 1", "accept s0001", "close t0001", "done", "reopen"]);
}
