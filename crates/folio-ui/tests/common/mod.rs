//! The window headless over a MemoryHost (in the style of CM.app's Draft tests): every test
//! builds its own host and runtime, with a frame clock that only moves forward.

#![allow(dead_code)]

pub mod beside;
mod motion;
mod pointer;

use folio_core::{Attrs, Author, Block, Content, Document, Kind, Op, Policy, ThreadId};
use folio_ui::{Host, MemoryHost, Options, Parts, Window, sample};
use rune::{App, Env, Key, KeyEvent, Mods, Runtime};

pub const SIZE: (f32, f32) = (980.0, 2600.0);
/// The outline opens over the text, or in the free margin beside it.
pub const NARROW: (f32, f32) = (560.0, 420.0);
pub const WIDE: (f32, f32) = (1200.0, 860.0);

/// A fixed clock: the statuses read it.
pub fn clock() -> i64 {
    1_000_000
}

pub struct Win {
    pub rt: Runtime<Window>,
    pub host: MemoryHost,
}

/// folio's sample in the standalone window.
pub fn window() -> Win {
    open(MemoryHost::new(sample::document(), Policy::standalone()), None, SIZE)
}

/// The window of a host that has the outline, the search and the way to what waits.
pub fn navigated(doc: Document, policy: Policy, size: (f32, f32)) -> Win {
    open(MemoryHost::new(doc, policy).with_navigation(), None, size)
}

/// The window over `host`, with a host's parts, at `size`.
pub fn open(host: MemoryHost, parts: Option<Box<dyn FnOnce(Window) -> Window>>, size: (f32, f32)) -> Win {
    open_over(host.clone(), host, parts, size)
}

/// The window over `h`, a host of the test's own that keeps its document in `host`.
pub fn open_over(
    h: impl Host,
    host: MemoryHost,
    parts: Option<Box<dyn FnOnce(Window) -> Window>>,
    size: (f32, f32),
) -> Win {
    let mut rt = App::new(folio_ui::spec())
        .init(move || {
            let w = Window::with_clock(h, Options::default(), clock);
            match parts {
                Some(f) => f(w),
                None => w,
            }
        })
        .headless_runtime(size, Env::new(true, 1.0));
    rt.frame(0.0);
    let mut w = Win { rt, host };
    w.settle();
    w
}

/// The window over any host; `inner` keeps its document.
pub fn open_host(host: impl folio_ui::Host, inner: MemoryHost, size: (f32, f32)) -> Win {
    let mut rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(host, Options::default(), clock))
        .headless_runtime(size, Env::new(true, 1.0));
    rt.frame(0.0);
    let mut w = Win { rt, host: inner };
    w.settle();
    w
}

/// The window over `doc` with `parts`.
pub fn with_parts(doc: Document, parts: impl Parts, size: (f32, f32)) -> Win {
    let host = MemoryHost::new(doc, Policy::standalone());
    open(host, Some(Box::new(move |w: Window| w.with_parts(parts))), size)
}

pub fn tid(n: u32) -> ThreadId {
    ThreadId::from_number(n).unwrap()
}

/// A text block of the agent that the person has seen.
pub fn text_block(id: &str, text: &str) -> Block {
    Block {
        id: id.into(),
        section: None,
        heading: None,
        attrs: Attrs::default(),
        author: Author::Agent,
        depends_on: vec![],
        rewrite: false,
        seen: true,
        content: Content::Text { text: text.into() },
    }
}

impl Win {
    /// Lets motion finish (new elements take presses only once they are in).
    pub fn settle(&mut self) {
        // A choice waits for the time of a double click and then moves; what the last moment of a
        // frame starts moves in the next one. No longer: a pen at work draws sixty times a second.
        self.rt.frame(0.7);
        self.rt.frame(0.35);
    }

    pub fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    pub fn disabled(&self, key: &str) -> bool {
        let els = self.rt.elements();
        let e = els.iter().find(|e| e.key.as_deref() == Some(key));
        e.unwrap_or_else(|| panic!("no element `{key}`")).disabled
    }

    /// The box of the element keyed `key` in the window: `[x, y, w, h]`.
    pub fn rect(&self, key: &str) -> [f32; 4] {
        let els = self.rt.elements();
        let e = els.iter().find(|e| e.key.as_deref() == Some(key));
        e.unwrap_or_else(|| panic!("no element `{key}`")).rect
    }

    /// The top of the element keyed `key` in the window.
    pub fn top(&self, key: &str) -> f32 {
        self.rect(key)[1]
    }

    /// The width of the left border of `key` as painted: the pixels of one colour from its edge.
    pub fn left_border(&mut self, key: &str) -> usize {
        let p = self.rt.capture_subtree_pixels(key).unwrap();
        let (width, height) = p.size();
        let rgba = p.rgba();
        let row = &rgba[(height / 2 * width * 4) as usize..];
        row.chunks(4).take_while(|px| *px == &row[..4]).count()
    }

    pub fn press(&mut self, key: &str) {
        self.settle();
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
    }

    /// Moves the pointer to the element, then presses it, as a hand does.
    pub fn click(&mut self, key: &str) {
        self.settle();
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_move(x, y);
        self.press(key);
    }

    /// Two presses in a row, as a double click (on one frame's clock).
    pub fn double_press(&mut self, key: &str) {
        self.settle();
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
    }

    /// A press alone: the test counts its own frames after it.
    pub fn tap(&mut self, key: &str) {
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
    }

    pub fn key(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.settle();
    }

    pub fn shift_cmd(&mut self, key: char) {
        let mods = Mods {
            cmd: true,
            shift: true,
            ..Default::default()
        };
        self.key(Key::Command(key), mods);
    }

    pub fn shift(&mut self, key: Key) {
        let mods = Mods {
            shift: true,
            ..Default::default()
        };
        self.key(key, mods);
    }

    /// The key of the element with the focus, when the focus shows.
    pub fn focus(&self) -> Option<String> {
        let e = self.rt.elements().into_iter().find(|e| e.focused)?;
        e.focus_visible.then_some(e.key).flatten()
    }

    /// The text drawn in the element keyed `key`, or in what is inside it.
    pub fn words(&self, key: &str) -> String {
        let els = self.rt.elements();
        let at = els.iter().position(|e| e.key.as_deref() == Some(key));
        let path = &els[at.unwrap_or_else(|| panic!("no element `{key}`"))].path;
        let mine = els.iter().filter(|e| e.path.starts_with(path.as_str()));
        mine.filter_map(|e| e.text.clone()).collect::<Vec<_>>().join(" ")
    }

    /// Turns the wheel over the page, as the person does.
    pub fn wheel(&mut self, dy: f32) {
        let [x, y, w, h] = self.rect("page");
        self.rt.wheel(x + w / 2.0, y + h / 2.0, dy);
        self.settle();
        self.settle();
    }

    /// The element keyed `key` starts on the page where the person sees it.
    pub fn on_page(&self, key: &str) -> bool {
        let [_, y, _, h] = self.rect("page");
        let top = self.top(key);
        top >= y && top < y + h
    }

    pub fn cmd(&mut self, key: Key) {
        let mods = Mods {
            cmd: true,
            ..Default::default()
        };
        self.key(key, mods);
    }

    /// Types into the focused field, as the person does.
    pub fn type_text(&mut self, t: &str) {
        self.key(Key::Text(t.into()), Mods::default());
    }

    /// Drags from the start of the text at `from` to the end of the one at `to`, with the button
    /// held, as the person selects.
    pub fn drag_over(&mut self, from: &str, to: &str) {
        self.settle();
        let ([x, y, _, h], [x2, y2, w2, h2]) = (self.rect(from), self.rect(to));
        self.rt.pointer_down(x + 1.0, y + h.min(20.0) / 2.0);
        self.settle();
        self.rt.pointer_move(x + 40.0, y + h.min(20.0) / 2.0);
        self.settle();
        self.rt.pointer_move(x2 + w2 - 1.0, y2 + h2 - 4.0);
        self.settle();
        self.rt.pointer_up(x2 + w2 - 1.0, y2 + h2 - 4.0);
        self.settle();
    }

    /// The key of the element that has the keyboard.
    pub fn focused(&mut self) -> Option<String> {
        let mut out = None;
        self.rt.update(|_, tx| out = tx.focused().map(str::to_owned));
        out
    }

    /// Selects bytes `range` of the drawn text at `key`.
    pub fn select(&mut self, key: &'static str, range: std::ops::Range<usize>) {
        self.rt.update(move |_, tx| tx.select_text(key, range));
        self.settle();
        self.settle();
    }

    /// ⌘C, and the text the window gives to the clipboard.
    pub fn copied(&mut self) -> Option<String> {
        self.cmd(Key::Command('c'));
        self.rt.take_copy_request().map(|c| c.content().text().to_owned())
    }

    pub fn last_op(&self) -> Option<Op> {
        self.host.applied().last().cloned()
    }
}

/// The window's words in the language of the tests.
pub fn text_of(key: &'static str) -> &'static str {
    folio_ui::texts::t(folio_ui::Lang::Ru, key)
}

pub fn person(w: &Win, kind: Kind) {
    w.host.apply(Op::person(kind)).unwrap();
}

pub fn agent(w: &Win, kind: Kind) {
    w.host.apply(Op::agent(kind)).unwrap();
}

/// The element is whole inside the window.
pub fn inside(w: &Win, key: &str, size: (f32, f32)) {
    let [x, y, width, height] = w.rect(key);
    assert!(
        x >= 0.0 && y >= 0.0 && x + width <= size.0 && y + height <= size.1 && width > 0.0 && height > 0.0,
        "`{key}` is not inside the window: {:?}",
        [x, y, width, height]
    );
}
