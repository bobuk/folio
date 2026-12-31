//! The page: the title and the TL;DR on top, the blocks with their threads, and the strip with
//! «Готово» at the bottom ([`crate::footer`]). The text stands in the middle of the window. The
//! question being written floats over it.

use folio_core::Section;
use rune::{Cx, El, ScrollSpec, Tx, col, el, row};
use rune_kit::{Button, ButtonVariant, MarkdownStyle};

use crate::footer::{self, footer};
use crate::look::Look;
use crate::media::{self, Spot, Words};
use crate::navigation::place;
use crate::places::{self, section_key};
use crate::say::{markdown, text};
use crate::search::{self, Field};
use crate::win::Window;
use crate::{
    agent, beside, blocks, call, changes, clean_copy, composer, motion, notifications, ordinary, panels, reattach,
    selection, share, tasks, undo, unfinished,
};

pub fn root(s: &Window, cx: &mut Cx<Window>) -> El {
    motion::begin(s, cx);
    let look = Look::of(s, cx);
    let k = look.k;
    composer::track_selection(s, cx);
    let entries = panels::track(s, cx);
    let parts = s.parts();
    let side = parts.side(s, look);
    beside::track(s, cx, side.is_some(), look);
    if let (Some(page), Some(footer)) = (tasks::page(s, look), tasks::footer(s, look)) {
        let window = col()
            .w_full()
            .h_full()
            .child(bar(cx, look, Default::default()))
            .child(page);
        let window = window.children(agent::alone(s, look)).child(footer);
        let root = rune_kit::root(window, parts.overlay(s, look));
        s.changes.sight.away(cx.window_focused());
        s.notifications.drew(cx.window_focused());
        return motion::end(s, watched(s, root));
    }
    motion::see::see(s, cx);
    if s.media.on {
        let column = cx.layout_size("column").map(|[w, _]| beside::text_width(s, w, look));
        s.media.begin(look, column, cx.env().scale);
    }
    let space = &look.page.space;
    // One selection goes over the title, the TL;DR and the blocks; what is said about them (a
    // thread, the history of a block) has one of its own.
    let mut column = col()
        .key("column")
        .grow(1.0)
        .min_w(0.0)
        .gap(space.parts)
        .selection_group(true);
    let text = [Some(head(s, look)), parts.after_tldr(s, look), Some(document(s, look))];
    for part in text.into_iter().flatten() {
        // The column of a page with cards may be wider than its text.
        column = column.child(if s.beside.on {
            part.max_w(space.column_width)
        } else {
            part
        });
    }
    column = beside::column(s, cx, column, look);
    let mut text_row = row()
        .w_full()
        .py(space.page)
        .pl(beside::left(s, cx, side.is_some(), look))
        .pr(space.page)
        .items_start()
        .child(column);
    if let Some(side) = side {
        text_row = text_row
            .gap(space.page)
            .child(row().key("side").items_start().child(side));
    }
    let mut page = col()
        .key("page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(k.c.bg_base)
        .scroll(ScrollSpec::default())
        // What comes above the text the person reads (an answer, a picture) does not move it.
        .scroll_anchor()
        .child(text_row);
    if s.media.on {
        s.media.ask();
    }
    page = page.on_scroll_offset_state(Window::rolled);
    if s.nav.can.any() {
        // Always in a row, so the page keeps its scroll when the outline comes and goes. That one
        // lies in the margin the text leaves it.
        page = page.min_w(0.0).h_full();
        page = row()
            .key("main")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(page)
            .children(panels::rail(s, &entries, look));
    }
    let window = col()
        .w_full()
        .h_full()
        .child(bar(cx, look, panels::tools(s, look)))
        .children(panels::strips(s, look))
        .child(page)
        .children(undo::panel(s, look, cx.window_size().1))
        .children(call::panel(s, look, cx.window_size().1))
        .children(share::panel(s, look, cx.window_size().1))
        .children(notifications::panel(s, look))
        .children(clean_copy::panel(s, look))
        .child(footer(s, look))
        .on_selection_change(selection::changed)
        .selection_menu(selection::menu, |s: &mut Window, id, c, tx: &mut Tx| {
            selection::picked_on(s, id, c, tx)
        });
    let mut layer: Vec<El> = match s.beside.moving {
        Some(_) => reattach::floating(s, look),
        None => composer::floating(s, look),
    }
    .into_iter()
    .chain(selection::bar(s, look))
    .collect();
    layer.extend(footer::list(s, look, cx.window_size()));
    layer.extend(panels::over(s, &entries, look, cx.window_size()));
    let over = [parts.overlay(s, look), media::overlay(s, cx, look)];
    let covered = over.iter().any(Option::is_some) || s.nav.help.is_some() || s.nav.over.borrow().is_some();
    layer.extend(over.into_iter().flatten());
    let root = rune_kit::root(window, layer);
    s.changes.sight.draw(cx.window_focused(), covered);
    s.notifications.drew(cx.window_focused());
    motion::end(s, watched(s, root))
}

/// The window tells what the person does in it, where the host follows changes, and that they came
/// to it, where the host has notifications.
fn watched(s: &Window, root: El) -> El {
    if !s.changes.on && !s.notifications.on() {
        return root;
    }
    let root = root.on_window_focus(|s: &mut Window, on, tx: &mut Tx| {
        s.notifications.focus(on);
        s.changes.sight.focus(on, tx);
    });
    if !s.changes.on {
        return root;
    }
    root.on_any_press(|s: &mut Window, _, _, tx: &mut Tx| s.changes.sight.act(tx))
        .on_key_preview(|s: &mut Window, _, tx: &mut Tx| {
            s.changes.sight.act(tx);
            false
        })
}

/// The window's own bar under the traffic lights, as CM's Draft window: the text scrolls below
/// it, never under the lights (the window draws its content to the top edge).
/// `tools`: the buttons at its left and right end.
pub(crate) fn bar<S: 'static>(cx: &mut Cx<S>, look: Look, tools: (Option<El>, Vec<El>)) -> El {
    let k = look.k;
    let inset = cx.titlebar_inset().max(0.0);
    let (left, right) = tools;
    let mut bar = row()
        .key("bar")
        .w_full()
        .min_h(38.0)
        .pl(if inset > 0.0 { inset + 16.0 } else { 16.0 })
        .pr(12.0)
        .center_y()
        .window_drag()
        .fill(k.c.bg_base)
        .border_sides([0.0, 0.0, 0.5, 0.0], k.c.border_weak);
    if !right.is_empty() {
        bar = bar.gap(look.page.space.inline);
    }
    bar.children(left).child(el().grow(1.0)).children(right)
}

fn head(s: &Window, look: Look) -> El {
    let k = look.k;
    let d = &s.snap.document;
    let title = d.meta.title.clone().unwrap_or_else(|| look.tr("untitled"));
    let mut h = col().key("head").w_full().gap(look.page.space.head);
    if let Some(p) = s.parts().header(s, look) {
        h = h.child(p);
    }
    let title = text(title).font(look.page.text.title).color(k.c.text_strong).wrap();
    h = h.child(search::paint(s, title, &Field::Title, k));
    if let Some(c) = &s.snap.conflict {
        h = h.child(line(look.tf("conflict", &[("what", c)]), look.holds, look).key("conflict"));
    }
    if let Some(e) = s.error.as_ref().filter(|e| e.at.is_none()) {
        h = h.child(line(e.text.clone(), look.holds, look).key("page-error"));
    }
    h = h
        .children(unfinished::error(s, look))
        .children(unfinished::lost(s, look))
        .children(changes::trouble(s, look))
        .children(undo::trouble(s, look));
    if let Some(t) = tldr(s, look) {
        h = h.child(t);
    }
    if !d.preamble.trim().is_empty() {
        let style = MarkdownStyle::from_kit(k)
            .body_font(look.page.text.body)
            .text(k.c.text_base);
        let md = markdown(&d.preamble).style(style);
        let words = Words {
            spot: Spot::Preamble,
            src: &d.preamble,
            signs: Vec::new(),
            marks: search::marks(s, &Field::Preamble),
            hit: s.hit_in(&Field::Preamble),
            coming: None,
            color: k.c.text_base,
        };
        h = h.child(media::draw(s, md, words, look, |md| {
            let md = crate::links::wire(md, look.accent);
            md.build(k).key("preamble").w_full().selection_group(false)
        }));
    }
    let n = s.unlooked();
    if n > 0 {
        h = h.child(
            row().child(
                Button::new(look.tf("seen_all", &[("n", &n.to_string())]))
                    .variant(ButtonVariant::Ghost)
                    .on_press(|s: &mut Window, tx: &mut Tx| {
                        // A press of assistive technology comes with no pointer.
                        s.changes.sight.act(tx);
                        s.look_all();
                    })
                    .build(k)
                    .key("seen-all"),
            ),
        );
    }
    h
}

fn line(t: String, color: rune::Color, look: Look) -> El {
    text(t).font(look.page.text.note).color(color).wrap()
}

fn tldr(s: &Window, look: Look) -> Option<El> {
    let d = &s.snap.document;
    let k = look.k;
    let lines = [
        ("decided", Some(d.tldr.decided.clone())),
        ("from_you", d.tldr.from_you.clone()),
        ("risk", d.tldr.risk.clone()),
    ];
    let (ty, space) = (&look.page.text, &look.page.space);
    let mut c = look.page.tldr.on(col().key("tldr").w_full().gap(space.lines));
    let mut any = false;
    for (key, l) in lines {
        let Some(l) = l.filter(|l| !l.trim().is_empty()) else {
            continue;
        };
        any = true;
        let words = text(l).font(ty.small).color(k.c.text_base).wrap().grow(1.0).min_w(0.0);
        c = c.child(
            row()
                .w_full()
                .gap(space.inline)
                .items_start()
                .child(text(look.tr(key)).font(ty.small_strong).color(k.c.text_strong))
                .child(search::paint(s, words, &Field::Tldr(key), k)),
        );
    }
    any.then_some(c)
}

/// The key of a section's title.
pub(crate) fn section_words(s: Section) -> &'static str {
    match s {
        Section::Goal => "section_goal",
        Section::What => "section_what",
        Section::Bounds => "section_bounds",
        Section::Check => "section_check",
        Section::FindingOut => "section_finding_out",
    }
}

/// The blocks, a section's under its title (CM's Draft); blocks with no section stand on their own.
fn document(s: &Window, look: Look) -> El {
    let k = look.k;
    let mut doc = col().key("doc").w_full().gap(look.page.space.blocks);
    let d = &s.snap.document;
    let gone = |all: Vec<&changes::Gone>| all.into_iter().map(|g| changes::gone(s, g, look)).collect::<Vec<_>>();
    doc = doc.children(gone(s.gone_alone()));
    if s.snap.readiness.empty && !d.done() {
        let words = text(look.tr("empty_page"))
            .font(look.page.text.body)
            .color(k.c.text_muted);
        doc = doc.child(words.wrap().key("empty-page"));
    }
    for (sec, range) in places::groups(&d.blocks) {
        let first = range.start;
        let blocks = d.blocks[range].iter().flat_map(|b| {
            let mut all = gone(s.gone_at(&b.id, true));
            all.push(blocks::block(s, b, look));
            all.extend(gone(s.gone_at(&b.id, false)));
            all
        });
        let Some(sec) = sec else {
            doc = doc.children(blocks);
            continue;
        };
        let key = section_key(d, sec, &d.blocks[first].id);
        let mut title = text(look.tr(section_words(sec)))
            .font(look.page.text.section)
            .selection_color(k.selection())
            .color(k.c.text_strong);
        if s.nav.can.any() || s.changes.on {
            title = place(s, title.key(format!("{key}-title")), look);
        }
        doc = doc.child(
            col()
                .key(key)
                .w_full()
                .gap(look.page.space.section)
                .child(title)
                .children(blocks),
        );
    }
    doc.children(beside::homeless(s, look))
        .children(ordinary::lost(s, look))
}
