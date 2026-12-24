//! The page: the title and the TL;DR on top, the blocks with their threads, and «Готово» at the
//! bottom with what holds it. The question being written floats over the text.

use folio_core::{Document, Readiness, Section};
use rune::{Cx, El, ScrollSpec, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Markdown, MarkdownStyle};

use crate::look::{Look, main_button};
use crate::win::Window;
use crate::{agent, blocks, composer, instructions, status, unfinished};

pub fn root(s: &Window, cx: &mut Cx<Window>) -> El {
    let look = Look::of(s, cx);
    let k = look.k;
    composer::track_selection(s, cx);
    let parts = s.parts();
    // CM's Draft window: the text on the left, up to the look's width.
    let space = &look.page.space;
    let mut column = col()
        .key("column")
        .grow(1.0)
        .min_w(0.0)
        .max_w(space.column_width)
        .gap(space.parts)
        .child(head(s, look));
    if let Some(p) = parts.after_tldr(s, look) {
        column = column.child(p);
    }
    column = column.child(document(s, look));
    let mut text_row = row().w_full().padding(space.page).items_start().child(column);
    if let Some(side) = parts.side(s, look) {
        text_row = text_row.gap(space.page).child(side);
    }
    let page = col()
        .key("page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(k.c.bg_base)
        .scroll(ScrollSpec::default())
        .child(text_row);
    let window = col()
        .w_full()
        .h_full()
        .child(bar(cx, look))
        .child(page)
        .children(agent::line(s, look))
        .child(footer(s, look));
    let mut layer: Vec<El> = composer::floating(s, look).into_iter().collect();
    layer.extend(parts.overlay(s, look));
    rune_kit::root(window, layer)
}

/// The window's own bar under the traffic lights, as CM's Draft window: the text scrolls below
/// it, never under the lights (the window draws its content to the top edge).
fn bar(cx: &mut Cx<Window>, look: Look) -> El {
    let k = look.k;
    let inset = cx.titlebar_inset().max(0.0);
    row()
        .key("bar")
        .w_full()
        .min_h(38.0)
        .pl(if inset > 0.0 { inset + 16.0 } else { 16.0 })
        .pr(12.0)
        .center_y()
        .window_drag()
        .fill(k.c.bg_base)
        .border_sides([0.0, 0.0, 0.5, 0.0], k.c.border_weak)
        .child(el().grow(1.0))
}

fn head(s: &Window, look: Look) -> El {
    let k = look.k;
    let d = &s.snap.document;
    let title = d.meta.title.clone().unwrap_or_else(|| look.tr("untitled"));
    let mut h = col().key("head").w_full().gap(look.page.space.head);
    if let Some(p) = s.parts().header(s, look) {
        h = h.child(p);
    }
    h = h.child(text(title).font(look.page.text.title).color(k.c.text_strong).wrap());
    if let Some(c) = &s.snap.conflict {
        h = h.child(line(look.tf("conflict", &[("what", c)]), look.holds, look).key("conflict"));
    }
    if let Some(e) = s.error.as_ref().filter(|e| e.at.is_none()) {
        h = h.child(line(e.text.clone(), look.holds, look).key("page-error"));
    }
    h = h
        .children(unfinished::error(s, look))
        .children(unfinished::lost(s, look));
    if let Some(t) = tldr(d, look) {
        h = h.child(t);
    }
    if !d.preamble.trim().is_empty() {
        let style = MarkdownStyle::from_kit(k)
            .body_font(look.page.text.body)
            .text(k.c.text_base);
        h = h.child(
            crate::links::wire(Markdown::new(d.preamble.clone()).style(style), look.accent)
                .build(k)
                .key("preamble")
                .w_full(),
        );
    }
    let n = s.unlooked();
    if n > 0 {
        h = h.child(
            row().child(
                Button::new(look.tf("seen_all", &[("n", &n.to_string())]))
                    .variant(ButtonVariant::Ghost)
                    .on_press(|s: &mut Window| s.look_all())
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

fn tldr(d: &Document, look: Look) -> Option<El> {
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
        c = c.child(
            row()
                .w_full()
                .gap(space.inline)
                .items_start()
                .child(text(look.tr(key)).font(ty.small_strong).color(k.c.text_strong))
                .child(text(l).font(ty.small).color(k.c.text_base).wrap().grow(1.0).min_w(0.0)),
        );
    }
    any.then_some(c)
}

fn section_key(s: Section) -> &'static str {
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
    let mut doc = col()
        .key("doc")
        .w_full()
        .gap(look.page.space.blocks)
        .selection_group(true)
        .on_selection_change(composer::take_selection);
    let blocks = &s.snap.document.blocks;
    let mut i = 0;
    while i < blocks.len() {
        let Some(sec) = blocks[i].section else {
            doc = doc.child(blocks::block(s, &blocks[i], look));
            i += 1;
            continue;
        };
        let mut group = col()
            .key(format!("section-{}", section_key(sec)))
            .w_full()
            .gap(look.page.space.section)
            .child(
                text(look.tr(section_key(sec)))
                    .font(look.page.text.section)
                    .color(k.c.text_strong),
            );
        while i < blocks.len() && blocks[i].section == Some(sec) {
            group = group.child(blocks::block(s, &blocks[i], look));
            i += 1;
        }
        doc = doc.child(group);
    }
    doc
}

/// The words of what holds Done, block by block.
pub fn holds(d: &Document, r: &Readiness, look: Look) -> Vec<String> {
    holds_as(d, r, look, |_| "holds_rewriting")
}

/// [`holds`], with the key of the words for a block that must be rewritten.
fn holds_as(d: &Document, r: &Readiness, look: Look, rewrite: impl Fn(&str) -> &'static str) -> Vec<String> {
    let name = |id: &str| agent::name(d, id);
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
            format!("«{quote}»")
        };
        out.push(look.tf("holds_thread", &[("what", &what)]));
    }
    out
}

/// «Готово» at the bottom, disabled with the list of what holds it, and the instructions that
/// remain (they do not hold it); after Done, the way back.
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
        let words = parts.done_line(s, look).unwrap_or_else(|| look.tr("done_state"));
        let action = parts.action(s, look).unwrap_or_else(|| {
            Button::new(look.tr("reopen"))
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut Window| {
                    s.op(folio_core::Kind::Reopen, None);
                })
                .build(k)
                .key("reopen")
        });
        return bar
            .child(text(words).font(ty.small_strong).color(look.accent).grow(1.0))
            .child(action);
    }
    let now = status::rewriting(&s.snap.agent, s.now);
    let list = holds_as(d, &s.snap.readiness, look, |id| {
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
            why = why.child(
                text(l)
                    .font(ty.small)
                    .color(k.c.text_muted)
                    .wrap()
                    .key(format!("hold-{i}")),
            );
        }
    }
    why = why.children(instructions::left(s, look));
    let done = parts.action(s, look).unwrap_or_else(|| {
        main_button(format!("{} ⌘D", look.tr("done")), look)
            .disabled(!s.snap.readiness.ready())
            .on_press(|s: &mut Window| s.done())
            .build(k)
            .key("done")
    });
    bar = bar.child(why).child(el().w(0.0)).child(done);
    bar
}
