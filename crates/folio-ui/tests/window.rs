//! The window headless over a MemoryHost (in the style of CM.app's Draft tests): every test
//! builds its own host and runtime, with a frame clock that only moves forward.

use folio_core::{Author, CharRange, Content, Kind, MessageId, Op, Policy, ThreadId};
use folio_ui::{Host, MemoryHost, Options, Window, sample};
use rune::{App, Env, Key, KeyEvent, Mods, Runtime};

const SIZE: (f32, f32) = (980.0, 2600.0);

/// A fixed clock: the statuses read it.
fn clock() -> i64 {
    1_000_000
}

struct Win {
    rt: Runtime<Window>,
    host: MemoryHost,
    t: f64,
}

fn window() -> Win {
    let host = MemoryHost::new(sample::document(), Policy::standalone());
    let h = host.clone();
    let mut rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(h, Options::default(), clock))
        .headless_runtime(SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    let mut w = Win { rt, host, t: 0.0 };
    w.settle();
    w
}

fn tid(n: u32) -> ThreadId {
    ThreadId::from_number(n).unwrap()
}

impl Win {
    /// Lets motion finish (new elements take presses only once they are in).
    fn settle(&mut self) {
        self.t += 2.0;
        self.rt.frame(self.t);
    }

    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    fn disabled(&self, key: &str) -> bool {
        let els = self.rt.elements();
        let e = els.iter().find(|e| e.key.as_deref() == Some(key));
        e.unwrap_or_else(|| panic!("no element `{key}`")).disabled
    }

    fn press(&mut self, key: &str) {
        self.settle();
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
    }

    fn cmd(&mut self, key: Key) {
        let mods = Mods {
            cmd: true,
            ..Default::default()
        };
        self.rt.key(KeyEvent { key, mods });
        self.settle();
    }

    /// Types into the focused field, as the person does.
    fn type_text(&mut self, t: &str) {
        self.rt.key(KeyEvent {
            key: Key::Text(t.into()),
            mods: Mods::default(),
        });
        self.settle();
    }

    fn last_op(&self) -> Option<Op> {
        self.host.applied().last().cloned()
    }
}

#[test]
fn the_window_shows_every_part_of_the_document() {
    let w = window();
    for key in [
        "head",
        "tldr",
        "block-goal",
        "decision-r1",
        "waits-r1",
        "opt-r1-0",
        "rec-r1-0",
        "thread-t0001",
        "msg-t0001.2",
        "suggestion-s0001",
        "diff-s0001",
        "live-t0003",
        "mark-store",
        "mark-goal",
        "done",
        "hold-0",
    ] {
        assert!(w.has(key), "no `{key}`");
    }
}

#[test]
fn a_selection_inside_bold_asks_on_its_source_characters() {
    let mut w = window();
    let drawn = "folio хранит план вместе с его обсуждением. Человек читает отдельным инструментом и \
                 спрашивает прямо в тексте.";
    let at = drawn.find("инструментом").unwrap();
    w.rt.update(move |_, tx| tx.select_text("md-goal/b0", at..at + "инструментом".len()));
    w.settle();
    w.settle();
    let c = w.rt.state.composer.as_ref().expect("no composer");
    assert_eq!((c.block.as_str(), c.anchor.quote.as_str()), ("goal", "инструментом"));
    w.type_text("Каким именно?");
    w.cmd(Key::Enter);
    let start = sample::INTRO[..sample::INTRO.find("инструментом").unwrap()]
        .chars()
        .count();
    let want = Op::person(Kind::Ask {
        thread: None,
        block: "goal".into(),
        range: Some(CharRange {
            start,
            end: start + "инструментом".chars().count(),
        }),
        text: "Каким именно?".into(),
    });
    assert_eq!(w.last_op(), Some(want));
    assert!(w.rt.state.composer.is_none(), "⌘Enter did not send");
    assert!(w.has("thread-t0004"), "the new thread does not show");
}

#[test]
fn a_click_on_an_option_picks_it_on_its_version() {
    let mut w = window();
    let base = w.host.document().block("r1").unwrap().content_version();
    w.press("opt-r1-1");
    let want = Op::person(Kind::Pick {
        block: "r1".into(),
        option: 1,
        base: Some(base),
    });
    assert_eq!(w.last_op(), Some(want));
    let doc = w.host.document();
    let Content::Decision(d) = &doc.block("r1").unwrap().content else {
        panic!("not a decision")
    };
    assert_eq!(d.chosen, Some(1));
    assert!(!w.has("waits-r1"), "a confirmed decision still waits");
}

#[test]
fn done_is_disabled_while_something_holds_it() {
    let mut w = window();
    assert!(w.disabled("done"));
    w.press("done");
    w.cmd(Key::Command('d'));
    assert!(!w.host.document().done(), "Done went through a waiting decision");
    w.press("opt-r1-0");
    assert!(!w.has("hold-0"), "the list of holds stayed");
    assert!(!w.disabled("done"));
    w.cmd(Key::Command('d'));
    assert!(w.host.document().done(), "⌘D did not finish");
    assert!(matches!(
        w.last_op().map(|o| o.kind),
        Some(Kind::Done { at: 1_000_000 })
    ));
    assert!(w.has("reopen"));
}

#[test]
fn a_reload_keeps_the_composer_text_and_finds_its_words_again() {
    let mut w = window();
    let at = "Документ живёт в файле Markdown ".len();
    w.rt.update(move |_, tx| tx.select_text("md-store/b0", at..at + "рядом".len()));
    w.settle();
    w.settle();
    w.type_text("пишу вопрос");
    // The agent answers a question and rewrites the block above the selected words.
    let q = MessageId::new(tid(3), 1);
    w.host
        .apply(Op::agent(Kind::Answer {
            thread: tid(3),
            to: Some(q),
            text: "Под цитатой.".into(),
        }))
        .unwrap();
    let base = w.host.document().block("store").unwrap().content_version();
    let text = format!("Коротко. {}", sample::STORE);
    w.host
        .apply(Op::agent(Kind::Revise {
            block: "store".into(),
            base,
            content: Content::Text { text },
            depends_on: None,
            heading: None,
        }))
        .unwrap();
    w.settle();
    assert!(w.has("msg-t0003.2"), "the answer did not show");
    let c = w.rt.state.composer.as_ref().expect("the composer closed on reload");
    assert_eq!(c.edit.text, "пишу вопрос");
    let start = "Коротко. Документ живёт в файле Markdown ".chars().count();
    assert_eq!((c.anchor.start, c.anchor.quote.as_str()), (start, "рядом"));
    assert!(
        w.has("why-s0001"),
        "a suggestion on an older text can still be accepted"
    );
    assert!(w.disabled("accept-s0001"));
}

#[test]
fn an_accepted_suggestion_rewrites_its_words() {
    let mut w = window();
    assert!(!w.disabled("accept-s0001"));
    w.press("accept-s0001");
    let doc = w.host.document();
    let text = doc.block("store").unwrap().text();
    assert!(text.contains("в файле Markdown в папке docs/plans."), "{text}");
    assert_eq!(doc.block("store").unwrap().author, Author::Person);
}

#[test]
fn a_reply_goes_to_its_thread_and_a_closed_thread_folds() {
    let mut w = window();
    w.rt.update(|s, _| *s.field(Some(&tid(1))) = rune::TextEdit::new("Понятно, спасибо."));
    w.press("send-reply-t0001");
    assert_eq!(
        w.last_op(),
        Some(Op::person(Kind::Reply {
            thread: tid(1),
            text: "Понятно, спасибо.".into()
        }))
    );
    w.press("close_thread-t0001");
    assert!(!w.has("msg-t0001.1"), "a closed thread stays open");
    w.press("thread-t0001");
    assert!(w.has("msg-t0001.1"), "a press did not unfold it");
}

#[test]
fn marks_on_the_margin_go_when_the_person_looked() {
    let mut w = window();
    assert!(w.has("mark-goal") && w.has("mark-store"));
    w.press("seen-all");
    assert!(!w.has("mark-goal") && !w.has("mark-store"), "the marks stayed");
    w.host
        .apply(Op::agent(Kind::Answer {
            thread: tid(3),
            to: None,
            text: "Новый ответ.".into(),
        }))
        .unwrap();
    w.settle();
    assert!(w.has("mark-store"), "a new answer has no mark");
}

#[test]
fn cmd_w_closes_the_window() {
    let mut w = window();
    w.cmd(Key::Command('w'));
    assert_eq!(w.rt.take_shell_request(), Some(rune::Shell::Close));
}

#[test]
fn the_window_follows_cms_look_while_it_is_open() {
    use folio_ui::{LookChoice, Mode, Saved, ThemeId};
    let mut w = window();
    assert_eq!(w.rt.state.cm, Saved::default(), "no look from the host: CM's defaults");
    let nord = Saved {
        theme: ThemeId::Nord,
        lang: "ru".into(),
        mode: Mode::Dark,
        size: 17,
    };
    w.host.set_look(Some(nord.clone()));
    w.settle();
    assert_eq!(w.rt.state.cm, nord, "the window did not take CM's new look");
    let s = &w.rt.state;
    assert_eq!(s.options.look.over(&s.cm), (ThemeId::Nord, Mode::Dark, 17));
    assert!(w.has("block-goal"), "the window does not draw in the new look");
    // A choice on the command line stays over CM's look.
    w.rt.update(|s, _| {
        s.options.look = LookChoice {
            theme: Some(ThemeId::Gruvbox),
            ..LookChoice::default()
        }
    });
    w.settle();
    let s = &w.rt.state;
    assert_eq!(s.options.look.over(&s.cm), (ThemeId::Gruvbox, Mode::Dark, 17));
    assert!(w.has("block-goal"));
}
