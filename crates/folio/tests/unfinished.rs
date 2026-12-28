//! What the person typed in folio's window and did not send is in the document's state at each edit
//! (SPEC §4): it is there after a kill, whole after a failed write, and nowhere else: not in the
//! document, not in the event log, not in what the agent reads.
#![cfg(feature = "window")]

mod common;

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::{Sandbox, folio, names, sandbox};
use folio::host::home::Platform;
use folio::host::store::Step;
use folio::host::unfinished::Shelf;
use folio::host::{self, DocFile, Home, Paths};
use folio::window::FileHost;
use folio_core::{Anchor, Kind, MessageKind, Op, ThreadId};
use folio_ui::{Host, Options, Place, Unfinished, Window};
use rstest::rstest;
use rune::{App, Env, Key, KeyEvent, Mods, Runtime};

const DOC: &str = "\
---
folio: 1
title: Tea
---

## Kettle {#kettle}

The blue kettle holds seven cups.

q> {#t0001.1 «blue»}
q> Why blue?
a> {#t0001.2 re=t0001.1}
a> It was on sale.

## Cups {#cups .decision}

Which cups?

- [x] a) Glass
- [ ] b) Clay
- own:

## Leaves {#leaves}

Green leaves stay in a tin.
";

/// Spaces at the ends, empty lines, joined emoji, a letter with its accent apart.
const TYPED: &str = "  Чай 👩\u{200d}🍳 cafe\u{301}?\n\n\t\"line\" two \\ \n ";

/// A document in a folder of its own.
struct Desk {
    dir: Sandbox,
}

impl Desk {
    fn new() -> Desk {
        let dir = sandbox();
        fs::write(dir.path().join("plan.md"), DOC).unwrap();
        Desk { dir }
    }

    fn file(&self) -> DocFile {
        self.dir.doc("plan.md")
    }

    fn notes(&self) -> PathBuf {
        Paths::of(&self.file()).unfinished()
    }

    fn shelf(&self) -> Shelf {
        Shelf::of(&self.file())
    }

    /// The files of the document's state, sorted.
    fn inside(&self) -> Vec<String> {
        names(self.file().state())
    }
}

fn item(place: Place, text: &str) -> Unfinished {
    let doc = folio_core::markdown::parse(DOC).doc;
    Unfinished {
        place,
        text: text.into(),
        base: doc.block("kettle").unwrap().content_version(),
        name: "Kettle".into(),
        source: "The blue kettle holds seven cups.".into(),
        start: String::new(),
        kind: MessageKind::Question,
    }
}

fn four() -> [Place; 4] {
    let words = "The blue kettle holds seven cups.";
    [
        Place::Ask(Anchor::capture("kettle", words, 4, 15).unwrap()),
        Place::Reply(ThreadId::from_number(1).unwrap()),
        Place::Own("cups".into()),
        Place::Edit("leaves".into()),
    ]
}

/// The window over a file, headless.
struct Win {
    rt: Runtime<Window>,
    t: f64,
}

impl Win {
    fn open(host: FileHost) -> Win {
        let mut rt = App::new(folio_ui::spec())
            .init(move || Window::with_clock(host, Options::default(), || 1_000_000))
            .headless_runtime((980.0, 1400.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let mut w = Win { rt, t: 0.0 };
        w.settle();
        w
    }

    fn settle(&mut self) {
        self.t += 2.0;
        self.rt.frame(self.t);
    }

    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    fn press(&mut self, key: &str, times: usize) {
        self.settle();
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_move(x, y);
        self.settle();
        for _ in 0..times {
            self.rt.pointer_down(x, y);
            self.rt.pointer_up(x, y);
        }
        self.settle();
    }

    fn key(&mut self, key: Key, cmd: bool) {
        let mods = Mods { cmd, ..Mods::default() };
        self.rt.key(KeyEvent { key, mods });
        self.settle();
    }

    /// Types `t` in place of what the field with the keyboard holds.
    fn fill(&mut self, t: &str) {
        self.key(Key::Command('a'), true);
        self.key(Key::Text(t.into()), false);
    }

    /// Types in each kind of field, and closes it with Esc.
    fn fill_all(&mut self, text: impl Fn(usize) -> String) {
        // The words are drawn in pieces when a card stands between them.
        let els = self.rt.elements();
        let words = els.iter().find(|e| {
            e.text
                .as_deref()
                .is_some_and(|t| t.starts_with("The blue kettle holds"))
        });
        let path = words.expect("the words are drawn").path.clone();
        self.rt.update(move |_, tx| tx.select_text(path, 4..15));
        self.settle();
        self.press("selection-comment", 1);
        for (n, (key, times)) in [("ask-field", 1), ("reply-t0001", 1), ("own-cups", 1), ("md-leaves", 2)]
            .into_iter()
            .enumerate()
        {
            self.press(key, times);
            self.fill(&text(n));
            self.key(Key::Escape, false);
        }
    }
}

#[test]
fn every_kind_of_input_comes_back_in_a_new_window_and_touches_nothing_else() {
    let desk = Desk::new();
    // A question and a choice of before: there is an event log to leave alone.
    host::apply(
        &desk.file(),
        Op::person(Kind::CloseThread {
            thread: ThreadId::from_number(1).unwrap(),
        }),
        5,
    )
    .unwrap();
    host::apply(
        &desk.file(),
        Op::person(Kind::ReopenThread {
            thread: ThreadId::from_number(1).unwrap(),
        }),
        6,
    )
    .unwrap();
    let paths = Paths::of(&desk.file());
    let all = || [paths.file.clone(), paths.events(), paths.base()].map(|p| fs::read(p).unwrap());
    let before = all();
    let text = |n: usize| format!("{n}{TYPED}");
    let mut w = Win::open(FileHost::new(&desk.file()));
    assert!(!desk.notes().exists(), "opening the window made a file");
    w.fill_all(text);
    drop(w);
    let kept = FileHost::new(&desk.file()).unfinished().unwrap().unwrap();
    let got: Vec<_> = kept.iter().map(|i| (i.place.clone(), i.text.clone())).collect();
    let want: Vec<_> = four().into_iter().enumerate().map(|(n, p)| (p, text(n))).collect();
    assert_eq!(got, want);
    let mut w = Win::open(FileHost::new(&desk.file()));
    let s = &w.rt.state;
    assert!(s.composer.is_none() && s.editor.is_none(), "a field opened by itself");
    assert_eq!(s.replies[&ThreadId::from_number(1).unwrap()].text, text(1));
    w.press("kept-open-kettle-0", 1);
    assert_eq!(w.rt.state.composer.as_ref().unwrap().edit.text, text(0));
    w.press("kept-open-cups-0", 1);
    assert_eq!(w.rt.state.editor.as_ref().unwrap().edit.text, text(2));
    w.press("kept-open-leaves-0", 1);
    assert_eq!(w.rt.state.editor.as_ref().unwrap().edit.text, text(3));
    assert_eq!(all(), before, "typing changed the document or its events");
}

/// A question is written as before the kinds, so a file of then reads and stays the same.
#[test]
fn an_unsent_instruction_is_kept_as_one_and_a_question_as_before_the_kinds() {
    let desk = Desk::new();
    let [ask, reply, ..] = four();
    desk.shelf().keep(&item(ask, "Why blue?")).unwrap();
    assert!(!fs::read_to_string(desk.notes()).unwrap().contains("\"kind\""));
    let order = Unfinished {
        kind: MessageKind::Instruction,
        ..item(reply, "Paint it.")
    };
    desk.shelf().keep(&order).unwrap();
    let kinds: Vec<_> = desk.shelf().read().unwrap().into_iter().map(|i| i.kind).collect();
    assert_eq!(kinds, [MessageKind::Question, MessageKind::Instruction]);
    let mut w = Win::open(FileHost::new(&desk.file()));
    w.press("reply-t0001", 1);
    w.key(Key::Enter, true);
    let work = host::load(&desk.file()).unwrap().parsed.doc.outcome().instructions;
    assert_eq!(work.len(), 1);
    assert_eq!(work[0].text, "Paint it.");
    assert_eq!(desk.shelf().read().unwrap().len(), 1, "the sent words stayed");
}

#[test]
fn sent_words_leave_the_file_and_the_others_stay() {
    let desk = Desk::new();
    let mut w = Win::open(FileHost::new(&desk.file()));
    w.fill_all(|n| format!("words {n}"));
    w.press("kept-open-leaves-0", 1);
    w.key(Key::Enter, true);
    let doc = host::load(&desk.file()).unwrap().parsed.doc;
    assert_eq!(doc.block("leaves").unwrap().text(), "words 3");
    let left: Vec<_> = desk.shelf().read().unwrap().into_iter().map(|i| i.place).collect();
    assert_eq!(left, four()[..3]);
    let w = Win::open(FileHost::new(&desk.file()));
    assert!(!w.has("kept-leaves-0"));
    assert_eq!(
        host::load(&desk.file()).unwrap().parsed.doc,
        doc,
        "a new window sent it again"
    );
}

/// The block goes from the file while its field is open, and comes back.
#[test]
fn an_open_field_whose_block_left_the_file_shows_its_words_apart() {
    let desk = Desk::new();
    let mut w = Win::open(FileHost::new(&desk.file()));
    w.press("md-leaves", 2);
    w.fill("my leaves");
    let cut = &DOC[..DOC.find("## Leaves").unwrap()];
    fs::write(desk.file(), cut).unwrap();
    w.rt.update(|s, _| s.reload());
    w.settle();
    assert!(w.has("lost-text-0"), "the words went with the block");
    assert_eq!(desk.shelf().read().unwrap()[0].text, "my leaves");
    fs::write(desk.file(), DOC).unwrap();
    w.rt.update(|s, _| s.reload());
    w.settle();
    assert!(!w.has("lost-text-0"));
    assert_eq!(w.rt.state.editor.as_ref().unwrap().edit.text, "my leaves");
}

#[test]
fn documents_of_one_folder_keep_their_input_apart() {
    let desk = Desk::new();
    let other = desk.dir.doc("plan.txt");
    fs::write(&other, DOC).unwrap();
    let [_, _, own, _] = four();
    desk.shelf().keep(&item(own.clone(), "mine")).unwrap();
    assert_eq!(Shelf::of(&other).read().unwrap(), []);
    Shelf::of(&other).keep(&item(own.clone(), "other")).unwrap();
    Shelf::of(&other).discard(&own).unwrap();
    assert_eq!(desk.shelf().read().unwrap()[0].text, "mine");
}

#[test]
fn two_windows_that_write_at_once_lose_no_place() {
    let desk = Desk::new();
    std::thread::scope(|s| {
        for w in 0..4 {
            let shelf = desk.shelf();
            s.spawn(move || {
                for n in 0..10 {
                    shelf.keep(&item(Place::Edit(format!("b{w}")), &n.to_string())).unwrap();
                }
            });
        }
    });
    let mut kept: Vec<_> = desk
        .shelf()
        .read()
        .unwrap()
        .into_iter()
        .map(|i| (i.place, i.text))
        .collect();
    kept.sort_by_key(|(p, _)| format!("{p:?}"));
    let want: Vec<_> = (0..4).map(|w| (Place::Edit(format!("b{w}")), "9".to_owned())).collect();
    assert_eq!(kept, want);
}

#[rstest]
#[case::half_written(Step::Half)]
#[case::not_renamed(Step::Synced)]
fn a_failed_write_keeps_the_record_before_whole_and_shows(#[case] step: Step) {
    let desk = Desk::new();
    let broken = Arc::new(AtomicBool::new(false));
    let now = broken.clone();
    let shelf = desk.shelf().with_fault(Arc::new(move |s| {
        if s == step && now.load(Ordering::SeqCst) {
            return Err(io::Error::other("no room"));
        }
        Ok(())
    }));
    let mut w = Win::open(FileHost::new(&desk.file()).with_shelf(shelf));
    w.press("md-leaves", 2);
    w.fill("the first words");
    let whole = fs::read(desk.notes()).unwrap();
    let files = desk.inside();
    broken.store(true, Ordering::SeqCst);
    w.fill("the second words, longer than the first ones");
    assert!(w.has("kept-error"), "the failure does not show");
    assert_eq!(fs::read(desk.notes()).unwrap(), whole);
    assert_eq!(desk.inside(), files, "a part of a file stayed");
    // Dropping fails too: the record stays whole until it can go.
    w.press("edit-drop", 1);
    assert_eq!(fs::read(desk.notes()).unwrap(), whole);
    assert!(w.has("kept-error"));
    broken.store(false, Ordering::SeqCst);
    w.rt.update(|s, _| s.clock = || 1_000_001);
    w.settle();
    assert!(!w.has("kept-error"));
    assert_eq!(desk.shelf().read().unwrap(), []);
}

/// `item` stands for a file this folio wrote, with one thing changed.
#[rstest]
#[case::cut(|s: &str| s[..s.len() / 2].to_owned())]
#[case::newer(|s: &str| s.replace("\"folio_unfinished\": 1", "\"folio_unfinished\": 2"))]
#[case::unknown_field(|s: &str| s.replace("\"start\"", "\"mood\": \"calm\", \"start\""))]
#[case::unknown_part_of_a_quote(|s: &str| s.replace("\"quote\"", "\"mood\": \"calm\", \"quote\""))]
#[case::unknown_place(|s: &str| s.replace("\"ask\"", "\"sing\""))]
#[case::not_ours(|_: &str| "[]".to_owned())]
#[case::empty(|_: &str| String::new())]
fn a_file_folio_cannot_read_is_never_written_over(#[case] change: fn(&str) -> String) {
    let desk = Desk::new();
    let [ask, _, own, _] = four();
    desk.shelf().keep(&item(ask.clone(), "words")).unwrap();
    let ours = fs::read_to_string(desk.notes()).unwrap();
    let theirs = change(&ours);
    assert_ne!(theirs, ours, "the case changes nothing");
    fs::write(desk.notes(), &theirs).unwrap();
    assert!(desk.shelf().read().is_err());
    assert!(desk.shelf().keep(&item(own, "new")).is_err());
    assert!(desk.shelf().discard(&ask).is_err());
    let mut w = Win::open(FileHost::new(&desk.file()));
    assert!(w.has("kept-error"), "the window does not say it");
    w.press("md-leaves", 2);
    w.fill("typed anyway");
    w.key(Key::Escape, false);
    assert!(w.has("kept-leaves-0"), "the words went from the window too");
    assert_eq!(fs::read_to_string(desk.notes()).unwrap(), theirs);
}

#[test]
fn a_folder_that_takes_no_files_is_said_and_the_words_stay_in_the_window() {
    let desk = Desk::new();
    let state = desk.dir.home().state().to_path_buf();
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("documents"), "a file in its place").unwrap();
    let mut w = Win::open(FileHost::new(&desk.file()));
    w.press("md-leaves", 2);
    w.fill("typed anyway");
    assert!(w.has("kept-error"));
    assert_eq!(w.rt.state.editor.as_ref().unwrap().edit.text, "typed anyway");
}

/// Says where the child of the kill test works; without it the child's tests do nothing.
const DESK: &str = "FOLIO_TEST_UNFINISHED";

/// The document of the desk in the child: the same home, given by its folder.
fn child_doc(work: &std::ffi::OsStr) -> DocFile {
    let work = Path::new(work);
    Home::new(&common::home_of(work).unwrap(), None, Platform::HERE)
        .unwrap()
        .doc(&work.join("plan.md"))
        .unwrap()
}

fn child(test: &str, dir: &Path) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", test, "--nocapture", "--ignored"])
        .env(DESK, dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    c
}

#[test]
#[ignore = "a child of `words_are_there_after_the_program_is_killed`"]
fn child_types_and_waits() {
    let Some(dir) = std::env::var_os(DESK) else { return };
    let mut w = Win::open(FileHost::new(&child_doc(&dir)));
    w.press("md-leaves", 2);
    w.fill("not the last words");
    w.fill(TYPED);
    let e = w.rt.state.editor.as_ref().unwrap();
    assert_eq!(e.edit.text, TYPED);
    assert!(!w.has("kept-error"));
    writeln!(io::stdout(), "\nKEPT").unwrap();
    // Nothing closes the field or the window: the parent kills this process here.
    let _ = io::stdin().read(&mut [0u8]);
    panic!("nobody killed the child");
}

#[test]
#[ignore = "a child of `words_are_there_after_the_program_is_killed`"]
fn child_opens_them_again() {
    let Some(dir) = std::env::var_os(DESK) else { return };
    let mut w = Win::open(FileHost::new(&child_doc(&dir)));
    w.press("kept-open-leaves-0", 1);
    let text = &w.rt.state.editor.as_ref().unwrap().edit.text;
    writeln!(io::stdout(), "\nTEXT {}", serde_json::to_string(text).unwrap()).unwrap();
}

#[test]
fn words_are_there_after_the_program_is_killed() {
    let desk = Desk::new();
    let mut first = child("child_types_and_waits", &desk.dir.path()).spawn().unwrap();
    let mut lines = BufReader::new(first.stdout.take().unwrap()).lines();
    let said = lines.by_ref().map_while(Result::ok).any(|l| l == "KEPT");
    // Only this child, by its handle.
    first.kill().unwrap();
    let end = first.wait().unwrap();
    assert!(said, "the child kept nothing");
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&end),
        Some(9),
        "it ended by itself"
    );
    assert!(!end.success());
    let out = child("child_opens_them_again", &desk.dir.path()).output().unwrap();
    let out = String::from_utf8(out.stdout).unwrap();
    let text = out
        .lines()
        .find_map(|l| l.strip_prefix("TEXT "))
        .expect("the new process opened nothing");
    assert_eq!(serde_json::from_str::<String>(text).unwrap(), TYPED);
    assert_eq!(fs::read_to_string(desk.file()).unwrap(), DOC);
}

/// Nothing the agent reads has a word of it.
#[test]
fn no_command_shows_unfinished_words() {
    let desk = Desk::new();
    const SECRET: &str = "sentinel-7c1f";
    let mut w = Win::open(FileHost::new(&desk.file()));
    w.fill_all(|n| format!("{SECRET} {n}"));
    assert!(fs::read_to_string(desk.notes()).unwrap().contains(SECRET));
    let run = |args: &[&str]| {
        let r = folio(&desk.dir.path(), args, None);
        assert_eq!(r.code, 0, "{args:?}: {}", r.err);
        assert!(!r.out.contains(SECRET) && !r.err.contains(SECRET), "{args:?} shows it");
        r.out
    };
    run(&["show", "plan.md"]);
    run(&["show", "plan.md", "--json"]);
    run(&["pending", "plan.md", "--json"]);
    run(&["wait", "plan.md", "--timeout", "0", "--json"]);
    run(&["wait", "plan.md", "--since", "0", "--timeout", "0", "--json"]);
    run(&["result", "plan.md", "--json"]);
    run(&["done", "plan.md"]);
    let review = run(&["review", "plan.md", "--no-window", "--json"]);
    assert!(review.contains("done"), "the review did not get to its end: {review}");
    let log = fs::read_to_string(Paths::of(&desk.file()).events()).unwrap();
    assert!(!log.contains(SECRET));
}
