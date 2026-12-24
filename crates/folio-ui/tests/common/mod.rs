//! The window headless over a MemoryHost (in the style of CM.app's Draft tests): every test
//! builds its own host and runtime, with a frame clock that only moves forward.

#![allow(dead_code)]

use folio_core::{Attrs, Author, Block, Content, Document, Op, Policy, ThreadId};
use folio_ui::{MemoryHost, Options, Parts, Window, sample};
use rune::{App, Env, Key, KeyEvent, Mods, Runtime};

pub const SIZE: (f32, f32) = (980.0, 2600.0);

/// A fixed clock: the statuses read it.
pub fn clock() -> i64 {
    1_000_000
}

pub struct Win {
    pub rt: Runtime<Window>,
    pub host: MemoryHost,
    pub t: f64,
}

/// folio's sample in the standalone window.
pub fn window() -> Win {
    open(MemoryHost::new(sample::document(), Policy::standalone()), None, SIZE)
}

/// The window over `host`, with a host's parts, at `size`.
pub fn open(host: MemoryHost, parts: Option<Box<dyn FnOnce(Window) -> Window>>, size: (f32, f32)) -> Win {
    let h = host.clone();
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
    let mut w = Win { rt, host, t: 0.0 };
    w.settle();
    w
}

/// The window over any host; `inner` keeps its document.
pub fn open_host(host: impl folio_ui::Host, inner: MemoryHost, size: (f32, f32)) -> Win {
    let mut rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(host, Options::default(), clock))
        .headless_runtime(size, Env::new(true, 1.0));
    rt.frame(0.0);
    let mut w = Win {
        rt,
        host: inner,
        t: 0.0,
    };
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
        self.t += 2.0;
        self.rt.frame(self.t);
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

    pub fn key(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.settle();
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
