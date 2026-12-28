//! How the ways through a document look ([`crate::navigation`], [`crate::search`]): the buttons in
//! the window's bar, the outline beside the text or over it, the search and its count, the words
//! when there is no place to go to, and the list of keys. A host that turned none of it on has
//! none of these elements.

use rune::{Cx, El, Icon, KeyEvent, Tx, col, el, row};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant};

use crate::changes;
use crate::clean_copy;
use crate::icons;
use crate::look::{Look, field};
use crate::navigation::{Can, Entry, WIDE};
use crate::notifications;
use crate::places::{Target, block_of, place_key};
use crate::say::text;
use crate::search;
use crate::share;
use crate::win::Window;

/// The room around a panel over the text.
const EDGE: f32 = 8.0;
/// Under the top of the page a block counts as the one being read.
const READING: f32 = 32.0;

/// A control of the panels: Tab reaches it, Enter and Space press it, and the focus shows.
pub(crate) fn control(e: El, look: Look) -> El {
    e.focusable(true)
        .tab_always(true)
        .press_on_return()
        .focus_ring(2.0, 1.0, look.accent)
}

/// A button with a sign, and its words for a tooltip and a screen reader.
pub(crate) fn sign<M>(
    key: &str,
    icon: &'static Icon,
    words: String,
    look: Look,
    press: impl rune::IntoPressHandler<M>,
) -> El {
    let b = IconButton::new(icon)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .help(words.clone())
        .label(words)
        .on_press(press)
        .build(look.k);
    control(b, look).key(key)
}

/// The buttons of the window's bar: the outline on the left, the rest on the right.
pub(crate) fn tools(s: &Window, look: Look) -> (Option<El>, Vec<El>) {
    let can = s.nav.can;
    let outline = can.outline.then(|| {
        let words = format!("{} ⇧⌘O", look.tr("outline"));
        sign(
            "nav-outline",
            &icons::OUTLINE,
            words,
            look,
            |s: &mut Window, tx: &mut Tx| s.toggle_outline(tx),
        )
    });
    let mut right: Vec<El> = changes::next_button(s, look).into_iter().collect();
    if can.attention {
        let n = s.attention().len();
        let next = Button::new(look.tf("next", &[("n", &n.to_string())]))
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .help(format!("{} ⇧⌘J", look.tr("next_help")))
            .on_press(|s: &mut Window, tx: &mut Tx| s.next_attention(tx))
            .build(look.k);
        right.push(control(next, look).key("nav-next"));
    }
    right.extend(share::button(s, look));
    right.extend(notifications::button(s, look));
    if can.search {
        let words = format!("{} ⌘F", look.tr("search"));
        right.push(sign(
            "nav-search",
            &icons::SEARCH,
            words,
            look,
            |s: &mut Window, tx: &mut Tx| s.press_search(tx),
        ));
    }
    right.extend(clean_copy::button(s, look));
    if can.any() {
        let words = format!("{} ⌘/", look.tr("help"));
        right.push(sign(
            "nav-help",
            &icons::HELP,
            words,
            look,
            |s: &mut Window, tx: &mut Tx| s.open_help(tx),
        ));
    }
    (outline, right)
}

/// Before the view: whether the outline stands beside the text, and the place being read. That is
/// the place the person came to; after they scrolled, the last one that starts above the page's
/// first lines, and at the end of the page the last one.
pub(crate) fn track(s: &Window, cx: &mut Cx<Window>) -> Vec<Entry> {
    s.nav.wide.set(cx.window_width() >= WIDE);
    if s.nav.wide.get() {
        // The outline over the text is closed for good: it takes no Escape and gives no focus back.
        s.nav.over.take();
    }
    if !s.nav.can.outline {
        return Vec::new();
    }
    let d = &s.snap.document;
    let entries = s.entries();
    let line = cx.window_layout_with("page", |r| r[1]).unwrap_or_default() + READING;
    let above = |e: &Entry| cx.window_layout_with(&place_key(d, &e.target), move |r| r[1] <= line) == Some(true);
    let scrolled = entries.iter().rposition(above);
    let came = s.came_to().and_then(|t| match t {
        Target::Section(..) | Target::Gone(_) => entries.iter().position(|e| &e.target == t),
        t => {
            let block = Target::Block(block_of(d, t)?);
            entries.iter().position(|e| e.target == block)
        }
    });
    let read = if s.nav.end {
        entries.len().checked_sub(1)
    } else {
        scrolled
    };
    let at = came.or(read).unwrap_or(0);
    *s.nav.current.borrow_mut() = entries.get(at).map(|e| e.target.clone());
    entries
}

/// The rows of the outline, in a list that scrolls and keeps the current one in view.
fn rows(s: &Window, entries: &[Entry], look: Look) -> El {
    let current = s.nav.current.borrow().clone();
    let list = entries.iter().map(|e| {
        let on = current.as_ref() == Some(&e.target);
        entry(s, e, on, look)
    });
    col()
        .key("outline-list")
        .w_full()
        .min_h(0.0)
        .shrink()
        .padding(EDGE)
        .gap(look.page.space.tight)
        .scroll(rune::ScrollSpec::default())
        .scroll_margin(EDGE)
        .children(list)
}

fn entry(s: &Window, e: &Entry, on: bool, look: Look) -> El {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let id = s.row_key(&e.target);
    let title = matches!(e.target, Target::Section(..));
    let mut label = e.words.clone();
    let changed = e.change.map(changes::row_words);
    let said = [e.waits.then_some("row_waits"), changed, e.new.then_some("row_new")];
    for key in said.into_iter().flatten() {
        label = format!("{label}, {}", look.tr(key));
    }
    let mut r = row()
        .key(id.clone())
        .w_full()
        .gap(space.inline)
        .items_center()
        .pl(if e.inside { 20.0 } else { 8.0 })
        .pr(8.0)
        .py(4.0)
        .radius(6.0)
        .cursor(rune::Cursor::Pointer)
        .help(e.words.clone())
        .label(label)
        .child(
            crate::say::label(&e.words)
                .font(if title { ty.small_strong } else { ty.small })
                .color(if on || title { k.c.text_strong } else { k.c.text_muted })
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );
    if e.waits {
        r = r.child(icons::ic(&icons::WARN, 12.0, look.holds).key(format!("{id}-waits")));
    }
    if let Some(kind) = e.change {
        r = r.child(changes::sign(kind, look).key(format!("{id}-change")));
    }
    if e.new {
        let dot = el().size(7.0, 7.0).radius(4.0).fill(look.accent);
        r = r.child(dot.key(format!("{id}-new")));
    }
    if on {
        let target = e.target.clone();
        r = r.fill(look.accent.alpha(0.14)).a11y_selected(true).autofocus().child(
            el().size(0.0, 0.0)
                .key("outline-current")
                .on_layout_tx(move |s: &mut Window, _, tx: &mut Tx| {
                    if s.nav.revealed.as_ref() == Some(&target) {
                        return tx.live_only();
                    }
                    s.nav.revealed = Some(target.clone());
                    tx.scroll_into_view_in("outline-list", s.row_key(&target));
                }),
        );
    }
    let target = e.target.clone();
    let r = r.on_press(move |s: &mut Window, tx: &mut Tx| s.go(target.clone(), tx));
    control(r, look).focus_ring(2.0, 0.0, look.accent)
}

/// The width of the outline: more for larger text.
pub(crate) fn width(look: Look) -> f32 {
    (look.page.text.small.size * 20.0).clamp(220.0, 300.0)
}

/// The outline beside the text.
pub(crate) fn rail(s: &Window, entries: &[Entry], look: Look) -> Option<El> {
    if !s.nav.can.outline || !s.nav.wide.get() || s.nav.hidden {
        return None;
    }
    let w = width(look);
    Some(
        col()
            .key("outline")
            .w(w)
            .min_w(w)
            .h_full()
            .min_h(0.0)
            .label(look.tr("outline"))
            .fill(look.k.c.bg_base)
            .border_sides([0.0, 0.5, 0.0, 0.0], look.k.c.border_weak)
            .on_key(|s: &mut Window, ev: &KeyEvent, tx: &mut Tx| s.escape_rail(ev, tx))
            .child(rows(s, entries, look)),
    )
}

/// The panels over the text: the outline of a narrow window, and the help on top of it.
pub(crate) fn over(s: &Window, entries: &[Entry], look: Look, (w, h): (f32, f32)) -> Vec<El> {
    let mut out = Vec::new();
    let top = 46.0;
    let card = |key: &str, left: f32, width: f32, head: El, body: El| {
        let k = look.k;
        let card = col()
            .key(key)
            .absolute(left, top)
            .w(width)
            .max_h((h - top - EDGE).max(0.0))
            .radius(10.0)
            .fill(k.c.surface_raised_base)
            .border(1.0, k.c.border_weak)
            .role("dialog")
            .modal_tx(true, |s: &mut Window, tx: &mut Tx| {
                s.close_panel(tx);
            })
            .on_escape(|s: &mut Window, tx: &mut Tx| s.escape(tx))
            .child(head)
            .child(body);
        el().key(format!("{key}-over"))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(k.c.bg_base.alpha(0.5))
            .child(card)
    };
    let head = |words: &str, close: &str| {
        row()
            .w_full()
            .items_center()
            .pl(EDGE * 2.0)
            .pr(EDGE)
            .pt(EDGE)
            .child(
                text(look.tr(words))
                    .font(look.page.text.block)
                    .color(look.k.c.text_strong)
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(closer(close, look))
    };
    if s.nav.over.borrow().is_some() {
        let wide = (width(look) + 60.0).min(w - 2.0 * EDGE);
        let title = head("outline", "outline-close");
        out.push(card("outline-panel", EDGE, wide, title, rows(s, entries, look)));
    }
    if s.nav.help.is_some() {
        let wide = (look.page.text.small.size * 38.0).min(w - 2.0 * EDGE);
        let left = ((w - wide) / 2.0).max(0.0);
        out.push(card(
            "help",
            left,
            wide,
            head("help", "help-close"),
            keys(commands(s.nav.can, s.instructions(), s.can_go_back), look),
        ));
    }
    out
}

/// The button that closes the top panel.
fn closer(key: &str, look: Look) -> El {
    let close = |s: &mut Window, tx: &mut Tx| {
        s.close_panel(tx);
    };
    sign(key, &icons::CLOSE, look.tr("close_panel"), look, close)
}

/// The keys of the window, as far as the host has them, with the key of their words.
fn commands(can: Can, instructions: bool, undo: bool) -> Vec<(&'static str, &'static str)> {
    let done = if can.attention { "key_done" } else { "key_done_only" };
    let all = [
        (can.outline, "⇧⌘O", "key_outline"),
        (can.search, "⌘F", "key_search"),
        (can.search, "Enter / ⇧Enter", "key_match"),
        (can.attention, "⇧⌘J", "next_help"),
        (true, "⌘Enter", "key_send"),
        (instructions, "⌘⇧I", "kind_help"),
        (undo, "⌘Z", "key_undo"),
        (true, "⌘D", done),
        (true, "⌘W", "key_close"),
        (true, "Esc", "key_escape"),
        (true, "⌘/", "key_help"),
    ];
    let mine = all.into_iter().filter(|(on, ..)| *on);
    mine.map(|(_, keys, words)| (keys, words)).collect()
}

fn keys(commands: Vec<(&'static str, &'static str)>, look: Look) -> El {
    let (k, ty) = (look.k, &look.page.text);
    let line = |(keys, words): (&'static str, &'static str)| {
        row()
            .key(format!("help-{words}"))
            .w_full()
            .gap(EDGE)
            .items_start()
            .child(
                text(keys)
                    .font(ty.small_strong)
                    .color(k.c.text_strong)
                    .w(ty.small.size * 8.0),
            )
            .child(
                text(look.tr(words))
                    .font(ty.small)
                    .color(k.c.text_base)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            )
    };
    col()
        .key("help-keys")
        .w_full()
        .min_h(0.0)
        .shrink()
        .padding(EDGE * 2.0)
        .gap(look.page.space.block)
        .scroll(rune::ScrollSpec::default())
        .children(commands.into_iter().map(line))
}

/// Under the bar: the search with its count, and the words when there is no place to go to.
pub(crate) fn strips(s: &Window, look: Look) -> Vec<El> {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let strip = |key: &str| {
        row()
            .key(key)
            .w_full()
            .gap(space.inline)
            .items_center()
            .px(16.0)
            .py(6.0)
            .fill(k.c.bg_base)
            .border_sides([0.0, 0.0, 0.5, 0.0], k.c.border_weak)
            .on_escape(|s: &mut Window, tx: &mut Tx| s.escape(tx))
    };
    let mut out = Vec::new();
    let find = &s.nav.search;
    if find.open.is_some() {
        let (count, color) = match find.active {
            Some(i) => (format!("{}/{}", i + 1, find.hits.len()), k.c.text_muted),
            None if find.edit.text.is_empty() => (String::new(), k.c.text_muted),
            None => (look.tr("search_none"), look.holds),
        };
        let step = |forward: bool| move |s: &mut Window, tx: &mut Tx| s.step_search(forward, tx);
        out.push(
            strip("search")
                .child(
                    field(&find.edit, ty.small, look.tr("search"), look)
                        .key("search-field")
                        .grow(1.0)
                        .min_w(0.0)
                        .label(look.tr("search"))
                        .focus_ring(2.0, 0.0, look.accent)
                        .on_edit(|s: &mut Window| &mut s.nav.search.edit)
                        .on_input_change(|s: &mut Window, tx: &mut Tx| s.typed_search(tx))
                        .on_input_key(search::on_key),
                )
                .child(text(count).font(ty.small).color(color).key("search-count"))
                .child(sign(
                    "search-prev",
                    &icons::UP,
                    look.tr("search_prev"),
                    look,
                    step(false),
                ))
                .child(sign(
                    "search-next",
                    &icons::DOWN,
                    look.tr("search_next"),
                    look,
                    step(true),
                ))
                .child(sign(
                    "search-close",
                    &icons::CLOSE,
                    look.tr("close_panel"),
                    look,
                    |s: &mut Window, tx: &mut Tx| s.close_search(tx),
                )),
        );
    }
    if let Some(what) = s.nav.notice {
        let words = text(look.tr(what.words())).font(ty.small).color(k.c.text_base);
        out.push(strip("notice").child(words.wrap().grow(1.0).min_w(0.0).key("notice-words")));
    }
    out
}

/// A line of what holds Done that leads to its place.
pub(crate) fn blocker(e: El, i: usize, look: Look) -> El {
    let e = e
        .color(look.accent)
        .cursor(rune::Cursor::Pointer)
        .on_press(move |s: &mut Window, tx: &mut Tx| s.go_blocker(i, tx));
    control(e, look)
}
