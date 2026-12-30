//! The preview over a real file: a review gives its result at Done and its window stays for the
//! tasks, and what the person sent comes to its end when the window is gone.
#![cfg(feature = "window")]

mod common;
mod task_common;

use std::io::{self, Write};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};

use folio::commands::queue::{Beside, beside};
use folio::host::tasks::desk::WindowDesk;
use folio::host::{self, HostError};
use folio::window::FileHost;
use folio_ui::{Host, Options, Window};
use rune::el::Shell;
use rune::{App, Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;
use task_common::*;

struct Win {
    rt: Runtime<Window>,
    desk: WindowDesk,
    t: f64,
}

impl Win {
    /// The window of a review of the world's file.
    fn review(w: &World) -> Win {
        let desk = WindowDesk::new(w.desk());
        let h = FileHost::new(&w.file()).with_tasks(desk.clone());
        let options = Options {
            close_on_done: true,
            ..Options::default()
        };
        let mut rt = App::new(folio_ui::spec())
            .init(move || Window::with_clock(h, options, || T))
            .headless_runtime((980.0, 2600.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let mut w = Win { rt, desk, t: 0.0 };
        w.settle();
        w
    }

    fn settle(&mut self) {
        for _ in 0..2 {
            self.t += 2.0;
            self.rt.frame(self.t);
        }
    }

    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    fn press(&mut self, key: &str) {
        self.settle();
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
    }

    fn cmd(&mut self, c: char) {
        let mods = Mods {
            cmd: true,
            ..Mods::default()
        };
        let key = Key::Command(c);
        self.rt.key(KeyEvent { key, mods });
        self.settle();
    }

    fn type_text(&mut self, field: &str, words: &str) {
        self.press(field);
        let (key, mods) = (Key::Text(words.into()), Mods::default());
        self.rt.key(KeyEvent { key, mods });
        self.settle();
    }

    fn closes(&mut self) -> bool {
        self.rt.take_shell_request() == Some(Shell::Close)
    }

    /// Waits for what goes on apart from the window.
    fn finish(&mut self) {
        self.desk.finish();
        self.settle();
    }
}

type Ended = Option<Result<(), String>>;

/// A window beside the stream: `turn` is what happens in it at each look.
struct Turns<'a> {
    turn: Box<dyn FnMut(usize) -> Ended + 'a>,
    turns: usize,
    closed: bool,
}

impl<'a> Turns<'a> {
    fn new(turn: impl FnMut(usize) -> Ended + 'a) -> Turns<'a> {
        Turns {
            turn: Box::new(turn),
            turns: 0,
            closed: false,
        }
    }
}

impl Beside for Turns<'_> {
    fn ended(&mut self) -> Ended {
        self.turns += 1;
        assert!(self.turns < 20, "the stream does not end");
        (self.turn)(self.turns)
    }

    fn close(&mut self) {
        self.closed = true;
    }
}

fn open_plan() -> String {
    PLAN.replace("state: done\ndone_at: 1000", "state: open")
}

fn lines(out: &[u8]) -> Vec<Value> {
    let text = std::str::from_utf8(out).unwrap();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// No signal came.
static GO: AtomicBool = AtomicBool::new(false);

#[test]
fn the_reader_has_the_whole_result_at_done_and_the_person_goes_on() {
    let w = with(&open_plan());
    let mut win = Win::review(&w);
    let mut out = Vec::new();
    let mut window = Turns::new(|turn| {
        if turn == 1 {
            win.press("done-tasks");
        }
        assert!(turn < 3, "the stream waits for the window");
        None
    });
    assert_eq!(beside(&w.file(), &mut window, &GO, &mut out).unwrap(), 0);
    assert!(!window.closed);
    drop(window);
    let lines = lines(&out);
    let result = lines.last().unwrap();
    let doc = host::read(&w.file()).unwrap().doc;
    assert_eq!(result["event"], "result");
    assert_eq!(result["result"], serde_json::to_value(doc.outcome()).unwrap());
    assert_eq!(lines[lines.len() - 2]["event"], "done");

    assert!(win.has("tasks") && !win.closes(), "the window stays with the tasks");
    win.press("dest-markdown");
    win.type_text("dest-field", "TODO.md");
    win.press("dest-check");
    win.finish();
    assert!(!w.path().join("TODO.md").exists());
    win.press("tasks-create");
    win.finish();
    assert_eq!(states(&w.desk()), ["created TODO.md"; 3]);
    assert_eq!(
        host::read(&w.file()).unwrap().doc,
        doc,
        "the document has no word of it"
    );
    win.press("tasks-close");
    assert!(win.closes(), "and it ends when the person leaves");
}

#[test]
fn a_window_closed_before_done_ends_the_stream_with_no_result() {
    let w = with(&open_plan());
    let mut out = Vec::new();
    let mut window = Turns::new(|_| Some(Ok(())));
    assert_eq!(beside(&w.file(), &mut window, &GO, &mut out).unwrap(), 0);
    assert!(!lines(&out).iter().any(|l| l["event"] == "result"));
}

#[test]
fn a_window_that_broke_is_an_error_of_the_review() {
    let w = with(&open_plan());
    let mut window = Turns::new(|_| Some(Err("exit status: 101".into())));
    let e = beside(&w.file(), &mut window, &GO, &mut Vec::new()).unwrap_err();
    assert!(matches!(e, HostError::Refused(ref why) if why.contains("101")), "{e}");
}

#[test]
fn a_signal_ends_the_stream_and_its_window() {
    let w = with(&open_plan());
    let stop = AtomicBool::new(true);
    let mut window = Turns::new(|_| None);
    assert_eq!(beside(&w.file(), &mut window, &stop, &mut Vec::new()).unwrap(), 0);
    assert!(window.closed);
}

/// Whoever read the stream is gone.
struct Gone;

impl Write for Gone {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_person_keeps_the_window_when_nobody_reads_the_stream() {
    let w = with(&open_plan());
    let mut win = Win::review(&w);
    let mut window = Turns::new(|turn| {
        if turn == 1 {
            win.cmd('d');
        }
        None
    });
    assert_eq!(beside(&w.file(), &mut window, &GO, &mut Gone).unwrap(), 0);
    assert!(!window.closed);
}

#[test]
fn what_was_sent_comes_to_its_end_when_the_window_is_closed() {
    let w = world();
    w.at(&cm());
    let (go, wait) = channel::<()>();
    let wait = Mutex::new(wait);
    // Each creation waits until the test lets it go on.
    w.fake.state().hook = Some(Arc::new(move || wait.lock().unwrap().recv().unwrap_or(())));
    let mut win = Win::review(&w);
    win.press("tasks-open");
    win.press("tasks-create");
    win.cmd('w');
    assert!(win.closes());
    let desk = win.desk.clone();
    drop(win);
    (0..3).for_each(|_| go.send(()).unwrap());
    desk.finish();
    assert!(states(&w.desk()).iter().all(|s| s.starts_with("created")));
}

#[test]
fn the_preview_opened_and_left_creates_nothing_and_writes_nothing() {
    let w = world();
    let mut win = Win::review(&w);
    assert!(!win.has("tasks"), "the preview opens only when the person asks for it");
    win.press("tasks-open");
    win.press("tasks-close");
    assert!(!win.has("tasks") && host::read(&w.file()).unwrap().doc.done());
    drop(win);
    assert!(w.fake.state().calls.is_empty(), "not even a look");
    assert!(!w.record().exists());
}

#[test]
fn a_file_has_tasks_only_where_the_window_was_given_them() {
    let w = world();
    assert!(FileHost::new(&w.file()).tasks().is_none());
}

#[test]
fn an_error_of_one_task_is_on_the_page_and_a_second_press_sends_the_rest() {
    let w = world();
    w.at(&cm());
    w.fake.will(&[Act::Make, Act::Refuse("no network")]);
    let mut win = Win::review(&w);
    win.press("tasks-open");
    win.press("tasks-create");
    win.finish();
    let p = win.rt.state.task_preview().unwrap().clone();
    assert!(win.has(&format!("task-state-{}", p.tasks[1].task.id)));
    assert_eq!(p.outgoing.len(), 2);
    win.press("tasks-create");
    win.finish();
    assert_eq!(win.rt.state.task_preview().unwrap().outgoing.len(), 0);
    assert_eq!(w.fake.sent().len(), 4);
}
