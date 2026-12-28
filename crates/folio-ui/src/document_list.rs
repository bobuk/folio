//! The window with the list of documents (SPEC §7), for a host that keeps several
//! ([`Host::documents`]): unfinished, recent and done ones, a search by title, a press opens
//! one in its own window, and one that is gone leaves the list with one press. The host
//! filters and orders; here is only what the person sees and does.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use folio_look::Saved;
use rune::{AppSpec, Cursor, Cx, El, KeyEvent, ScrollSpec, TextEdit, Tx, Waker, col, row};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::host::{DocumentGroup, DocumentRow, Host};
use crate::look::{Look, field};
use crate::say::text;
use crate::texts::Lang;
use crate::view;
use crate::win::{Options, now_secs};

/// The state of the list's window.
pub struct List {
    host: Box<dyn Host>,
    pub options: Options,
    /// CM's look as the host gave it last.
    pub cm: Saved,
    dirty: Arc<AtomicBool>,
    pub group: DocumentGroup,
    pub search: TextEdit,
    /// What the host gave for this group and search.
    pub rows: Vec<DocumentRow>,
    /// Why the host could not read the list.
    pub error: Option<String>,
    /// The document that did not open or leave the list, and why.
    pub refused: Option<(PathBuf, String)>,
    asked: Option<(DocumentGroup, String)>,
    at: i64,
    clock: fn() -> i64,
}

impl List {
    pub fn new(host: impl Host, options: Options) -> List {
        List::with_clock(host, options, now_secs)
    }

    pub fn with_clock(host: impl Host, options: Options, clock: fn() -> i64) -> List {
        let mut list = List {
            host: Box::new(host),
            options,
            cm: Saved::default(),
            dirty: Arc::default(),
            group: DocumentGroup::default(),
            search: TextEdit::new(""),
            rows: Vec::new(),
            error: None,
            refused: None,
            asked: None,
            at: clock(),
            clock,
        };
        list.reload();
        list
    }

    fn start(&mut self, waker: Waker) {
        let dirty = self.dirty.clone();
        self.host.watch(Arc::new(move || {
            dirty.store(true, Ordering::SeqCst);
            waker();
        }));
    }

    /// Asks the host again when it said so, when the person asks for something else, and each
    /// second: a document changes in an editor, and a listener falls silent, with no word.
    fn poll(&mut self, tx: &mut Tx) -> bool {
        tx.wake_after(std::time::Duration::from_secs(1));
        let now = (self.clock)();
        let ticked = std::mem::replace(&mut self.at, now) != now;
        let told = self.dirty.swap(false, Ordering::SeqCst);
        let same = self.asked.as_ref() == Some(&(self.group, self.search.text.clone()));
        (told || ticked || !same) && self.reload()
    }

    /// Reads the list and CM's look; true when something the person sees changed.
    pub fn reload(&mut self) -> bool {
        let before = (
            self.cm.clone(),
            self.rows.clone(),
            self.error.clone(),
            self.asked.clone(),
        );
        if let Some(l) = self.host.look() {
            self.options.lang = Lang::of_code(&l.lang);
            self.cm = l;
        }
        match self.host.documents(self.group, &self.search.text) {
            Some(Ok(rows)) => (self.rows, self.error) = (rows, None),
            Some(Err(e)) => self.error = Some(e),
            None => (self.rows, self.error) = (Vec::new(), None),
        }
        self.asked = Some((self.group, self.search.text.clone()));
        before
            != (
                self.cm.clone(),
                self.rows.clone(),
                self.error.clone(),
                self.asked.clone(),
            )
    }

    pub fn show(&mut self, group: DocumentGroup) {
        self.group = group;
        self.refused = None;
        self.reload();
    }

    /// Looks for `words` in the titles, as typed into the search.
    pub fn find(&mut self, words: &str) {
        self.search = TextEdit::new(words);
        self.reload();
    }

    pub fn open(&mut self, path: &Path) {
        let done = self.host.open_document(path);
        self.after(path, done);
    }

    pub fn forget(&mut self, path: &Path) {
        let done = self.host.forget_document(path);
        self.after(path, done);
    }

    fn after(&mut self, path: &Path, done: Result<(), String>) {
        self.refused = done.err().map(|e| (path.to_path_buf(), e));
        self.reload();
    }

    fn look(&self, cx: &mut Cx<List>) -> Look {
        let (theme, mode, size) = self.options.look.over(&self.cm);
        let look = Look::new(theme, mode.dark(cx.system_dark()), size, self.options.lang);
        self.host.restyle(look)
    }
}

/// The spec of the list's window; [`rune::App::init`] gives it a [`List`].
pub fn spec() -> AppSpec<List> {
    AppSpec {
        min_size: Some((480.0, 360.0)),
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        setup: Some(|s, waker| s.start(waker)),
        poll: Some(|s, _, tx| s.poll(tx)),
        on_key: Some(on_key),
        ..AppSpec::without_init("folio", (820.0, 720.0), root)
    }
}

fn on_key(_: &mut List, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let close = ev.is_command('w');
    if close {
        tx.close_window();
    }
    close
}

fn root(s: &List, cx: &mut Cx<List>) -> El {
    let look = s.look(cx);
    let k = look.k;
    let space = &look.page.space;
    let page = col()
        .key("list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(k.c.bg_base)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .max_w(space.column_width)
                .padding(space.page)
                .gap(space.block)
                .children(rows(s, look)),
        );
    let window = col()
        .w_full()
        .h_full()
        .child(view::bar(cx, look, Default::default()))
        .child(controls(s, look))
        .child(page);
    rune_kit::root(window, Vec::new())
}

fn group_key(g: DocumentGroup) -> &'static str {
    match g {
        DocumentGroup::Open => "list_open",
        DocumentGroup::Recent => "list_recent",
        DocumentGroup::Done => "list_done",
    }
}

/// The three groups and the search.
fn controls(s: &List, look: Look) -> El {
    let space = &look.page.space;
    let mut groups = row().gap(space.inline);
    for g in [DocumentGroup::Open, DocumentGroup::Recent, DocumentGroup::Done] {
        let on = s.group == g;
        groups = groups.child(
            Button::new(look.tr(group_key(g)))
                .variant(if on {
                    ButtonVariant::Neutral
                } else {
                    ButtonVariant::Ghost
                })
                .on_press(move |s: &mut List| s.show(g))
                .build(look.k)
                .key(group_key(g)),
        );
    }
    let column = col()
        .w_full()
        .max_w(space.column_width)
        .gap(space.block)
        .px(space.page)
        .pt(space.page)
        .child(groups)
        .child(
            field(&s.search, look.page.text.body, look.tr("list_search"), look)
                .key("list-search")
                .w_full()
                .label(look.tr("list_search"))
                .on_edit(|s: &mut List| &mut s.search)
                .on_escape(|s: &mut List, _| s.search = TextEdit::new("")),
        );
    // Beside the column the window has nothing of its own: it would be black.
    col().w_full().fill(look.k.c.bg_base).child(column)
}

fn note(words: String, color: rune::Color, look: Look) -> El {
    text(words).font(look.page.text.note).color(color).wrap()
}

fn rows(s: &List, look: Look) -> Vec<El> {
    if let Some(e) = &s.error {
        return vec![note(look.tf("error", &[("what", e)]), look.holds, look).key("list-error")];
    }
    if s.rows.is_empty() {
        let search = s.search.text.trim();
        let (key, words) = match (search, s.group) {
            ("", DocumentGroup::Open) => ("list-empty", look.tr("list_empty_open")),
            ("", DocumentGroup::Recent) => ("list-empty", look.tr("list_empty_recent")),
            ("", DocumentGroup::Done) => ("list-empty", look.tr("list_empty_done")),
            _ => ("list-nothing", look.tf("list_nothing", &[("what", search)])),
        };
        let words = text(words).font(look.page.text.body).color(look.k.c.text_muted);
        return vec![words.wrap().key(key)];
    }
    let lines = s.rows.iter().enumerate();
    lines.map(|(i, d)| document(s, i, d, look)).collect()
}

/// One document: the title, what goes on in it, when it changed and where it is.
fn document(s: &List, i: usize, d: &DocumentRow, look: Look) -> El {
    let k = look.k;
    let (ty, space) = (&look.page.text, &look.page.space);
    let quiet = k.c.text_muted;
    let part = |name: &str, words: String, color| note(words, color, look).key(format!("{name}-{i}"));
    let title = if d.missing { quiet } else { k.c.text_strong };
    let mut facts = row().w_full().gap(space.apart).items_center();
    if d.missing {
        facts = facts.child(part("missing", look.tr("list_missing"), look.holds));
    } else {
        let agent = if d.listening { "list_listening" } else { "not_listening" };
        let waiting = match d.waiting {
            0 => part("waiting", look.tr("list_no_waiting"), quiet),
            n => part("waiting", look.tf("list_waiting", &[("n", &n.to_string())]), look.holds),
        };
        let agent = part("agent", look.tr(agent), if d.listening { look.accent } else { quiet });
        facts = facts.child(waiting).child(agent);
        if d.done && s.group == DocumentGroup::Recent {
            facts = facts.child(part("done", look.tr("done"), quiet));
        }
    }
    if !d.changed.is_empty() {
        let words = look.tf("list_changed", &[("when", &d.changed)]);
        facts = facts.child(part("changed", words, quiet));
    }
    let mut c = look
        .page
        .thread
        .on(col().key(format!("document-{i}")).w_full().gap(space.tight))
        .child(
            text(&d.title)
                .font(ty.block)
                .color(title)
                .wrap()
                .key(format!("title-{i}")),
        )
        .child(facts)
        .child(part("path", d.path.display().to_string(), k.c.text_faint));
    if let Some(p) = &d.problem {
        c = c.child(part("problem", p.clone(), look.holds));
    }
    if let Some((_, e)) = s.refused.as_ref().filter(|(p, _)| *p == d.path) {
        c = c.child(part("refused", look.tf("error", &[("what", e)]), look.holds));
    }
    let path = d.path.clone();
    if d.missing {
        return c.child(
            row().child(
                Button::new(look.tr("list_forget"))
                    .variant(ButtonVariant::Ghost)
                    .control_size(ControlSize::Small)
                    .on_press(move |s: &mut List| s.forget(&path))
                    .build(k)
                    .key(format!("forget-{i}")),
            ),
        );
    }
    c.cursor(Cursor::Pointer)
        .label(d.title.clone())
        .on_press(move |s: &mut List| s.open(&path))
}
