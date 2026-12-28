//! The page: the title and the TL;DR on top, the blocks with their threads, and «Готово» at the
//! bottom with what holds it. The question being written floats over the text.

use folio_core::{Document, Readiness, Section};
use rune::{Cx, El, ScrollSpec, Tx, col, el, row};
use rune_kit::{Button, ButtonVariant, Markdown, MarkdownStyle};

use crate::look::{Look, main_button};
use crate::media::{self, Spot, Words};
use crate::navigation::place;
use crate::places::{self, section_key};
use crate::say::text;
use crate::search::{self, Field};
use crate::win::Window;
use crate::{
    agent, beside, blocks, call, changes, clean_copy, composer, instructions, notifications, ordinary, panels,
    reattach, selection, share, status, tasks, undo, unfinished,
};

pub fn root(s: &Window, cx: &mut Cx<Window>) -> El {
    let look = Look::of(s, cx);
    let k = look.k;
    composer::track_selection(s, cx);
    let entries = panels::track(s, cx);
    beside::track(s, cx, look);
    let parts = s.parts();
    if let (Some(page), Some(footer)) = (tasks::page(s, look), tasks::footer(s, look)) {
        let window = col()
            .w_full()
            .h_full()
            .child(bar(cx, look, Default::default()))
            .child(page);
        let window = window.children(agent::line(s, look)).child(footer);
        let root = rune_kit::root(window, parts.overlay(s, look));
        s.changes.sight.away(cx.window_focused());
        s.notifications.drew(cx.window_focused());
        return watched(s, root);
    }
    if s.media.on {
        let column = cx.layout_size("column").map(|[w, _]| beside::text_width(s, w, look));
        s.media.begin(look, column, cx.env().scale);
    }
    // CM's Draft window: the text on the left, up to the look's width.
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
    let mut text_row = row().w_full().padding(space.page).items_start().child(column);
    if let Some(side) = parts.side(s, look) {
        text_row = text_row.gap(space.page).child(side);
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
        page = page.on_scroll_offset_state(Window::page_moved);
    } else if s.nav.can.any() || s.changes.on {
        page = page.on_scroll_offset_state(Window::scrolled);
    }
    if s.nav.can.any() {
        // Always in a row, so the page keeps its scroll when the outline comes and goes.
        page = page.min_w(0.0).h_full();
        page = row()
            .key("main")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .children(panels::rail(s, &entries, look))
            .child(page);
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
        .children(agent::line(s, look))
        .child(footer(s, look))
        .on_selection_change(selection::changed)
        .selection_menu(selection::menu, |s: &mut Window, id, _, tx: &mut Tx| {
            selection::picked(s, id, tx)
        });
    let mut layer: Vec<El> = match s.beside.moving {
        Some(_) => reattach::floating(s, look),
        None => composer::floating(s, look),
    }
    .into_iter()
    .chain(selection::bar(s, look))
    .collect();
    layer.extend(panels::over(s, &entries, look, cx.window_size()));
    let over = [parts.overlay(s, look), media::overlay(s, cx, look)];
    let covered = over.iter().any(Option::is_some) || s.nav.help.is_some() || s.nav.over.borrow().is_some();
    layer.extend(over.into_iter().flatten());
    let root = rune_kit::root(window, layer);
    s.changes.sight.draw(cx.window_focused(), covered);
    s.notifications.drew(cx.window_focused());
    watched(s, root)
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
        let md = Markdown::new(d.preamble.clone()).selectable(true).style(style);
        let words = Words {
            spot: Spot::Preamble,
            src: &d.preamble,
            signs: Vec::new(),
            marks: search::marks(s, &Field::Preamble),
            hit: s.hit_in(&Field::Preamble),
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

/// The words of what holds Done, block by block.
pub fn holds(d: &Document, r: &Readiness, look: Look) -> Vec<String> {
    holds_as(d, r, false, look, |_| "holds_rewriting")
}

/// [`holds`], with the key of the words for a block that must be rewritten.
fn holds_as(
    d: &Document,
    r: &Readiness,
    short: bool,
    look: Look,
    rewrite: impl Fn(&str) -> &'static str,
) -> Vec<String> {
    let name = |id: &str| agent::name(d, id, short);
    let mut out = Vec::new();
    if r.empty {
        out.push(look.tr("holds_empty"));
    }
    out.extend(
        r.waiting
            .iter()
            .map(|id| look.tf("holds_waiting", &[("what", &name(id))])),
    );
    out.extend(
        r.rewriting
            .iter()
            .map(|id| look.tf(rewrite(id), &[("what", &name(id))])),
    );
    for t in &r.open_threads {
        let quote = d.thread(t).map(|t| t.anchor.quote.clone()).unwrap_or_default();
        let what = if quote.is_empty() {
            t.to_string()
        } else {
            format!("«{}»", if short { agent::brief(&quote) } else { quote })
        };
        out.push(look.tf("holds_thread", &[("what", &what)]));
    }
    out
}

/// «Готово» at the bottom, disabled with the list of what holds it, and the instructions that
/// remain (they do not hold it); after Done, the way back, unless the person changes a done
/// document.
fn footer(s: &Window, look: Look) -> El {
    let k = look.k;
    let d = &s.snap.document;
    let parts = s.parts();
    let (ty, space) = (&look.page.text, &look.page.space);
    let mut bar = row()
        .key("footer")
        .w_full()
        .gap(space.footer)
        .px(space.page)
        .py(space.footer)
        .items_center()
        .fill(k.c.bg_base)
        .border_sides([0.5, 0.0, 0.0, 0.0], k.c.border_weak);
    if d.done() {
        // Not «закрыт» where the person still changes it.
        let state = if s.edits_done() { "done" } else { "done_state" };
        let words = parts.done_line(s, look).unwrap_or_else(|| look.tr(state));
        // Where the person changes the document as it is, there is nothing to go back for.
        let reopen = || {
            Button::new(look.tr("reopen"))
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut Window| {
                    s.op(folio_core::Kind::Reopen, None);
                })
                .build(k)
                .key("reopen")
        };
        let action = parts.action(s, look).or_else(|| (!s.edits_done()).then(reopen));
        return bar
            .child(text(words).font(ty.small_strong).color(look.accent).grow(1.0))
            .children(tasks::button(s, look))
            .children(action);
    }
    let now = status::rewriting(&s.snap.agent, s.now);
    let list = holds_as(d, &s.snap.readiness, s.media.on, look, |id| {
        if s.path().is_none() || now.contains(id) {
            "holds_rewriting"
        } else {
            "holds_rewrite_waits"
        }
    });
    let mut why = col().key("holds").grow(1.0).min_w(0.0).gap(space.tight);
    if list.is_empty() {
        why = why.child(text(look.tr("ready")).font(ty.small).color(k.c.text_muted));
    } else {
        why = why.child(text(look.tr("holds")).font(ty.small_strong).color(look.holds));
        for (i, l) in list.into_iter().enumerate() {
            let l = text(l)
                .font(ty.small)
                .color(k.c.text_muted)
                .wrap()
                .key(format!("hold-{i}"));
            why = why.child(if s.nav.can.attention {
                panels::blocker(l, i, look)
            } else {
                l
            });
        }
    }
    why = why.children(instructions::left(s, look));
    let done = parts.action(s, look).unwrap_or_else(|| {
        // Where the host has the way to what waits, the button leads to what holds Done.
        let ready = s.snap.readiness.ready();
        let leads = !ready && s.nav.can.attention;
        main_button(
            format!("{} ⌘D", look.tr(if leads { "done_held" } else { "done" })),
            look,
        )
        .disabled(!ready && !leads)
        .press_on_return(s.nav.can.attention)
        .on_press(|s: &mut Window, tx: &mut Tx| s.finish(tx))
        .build(k)
        .key("done")
    });
    bar = bar.child(why).child(el().w(0.0)).child(done);
    bar
}
