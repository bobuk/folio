//! The strip at the bottom (SPEC §7): what the agent does on the left, and on the right what is
//! left before Done, the way to the next of it, and Done itself. In a narrow window the agent stands
//! above the buttons. Over the strip: the list of what holds Done, and why Done did not go through.

use rune::{Align, El, Side, Tx, col, el, row};
use rune_kit::{Button, ButtonVariant};

use crate::blockers::{Row, row_key, rows};
use crate::icons;
use crate::look::{Look, done_button};
use crate::motion::{Effect, count};
use crate::panels::control;
use crate::say::{label, text};
use crate::win::Window;
use crate::{agent, instructions, tasks};

/// The list of what holds Done.
const LIST: f32 = 372.0;
/// Its greatest height, and the part of the window it takes at most.
const LIST_HEIGHT: f32 = 440.0;
const LIST_PART: f32 = 0.54;
/// Around the list.
const EDGE: f32 = 8.0;
/// The mark of what waits.
pub(crate) const DOT: f32 = 7.0;

/// A mark of what waits: full for the person, a ring for the agent.
pub(crate) fn dot(agent: bool, look: Look) -> El {
    let e = el().size(DOT, DOT).min_w(DOT).radius(DOT / 2.0);
    match agent {
        true => e.border(1.2, look.k.c.text_muted),
        false => e.fill(look.holds),
    }
}

/// A button of the strip.
fn button(words: String, on: bool) -> Button {
    let b = Button::new(words).variant(ButtonVariant::Ghost);
    if on { b.variant(ButtonVariant::Neutral) } else { b }
}

/// The strip, with the reason above it when Done did not go through.
pub fn footer(s: &Window, look: Look) -> El {
    let k = look.k;
    let (ty, space) = (&look.page.text, &look.page.space);
    let d = &s.snap.document;
    let mut left: Vec<El> = agent::line(s, look).into_iter().collect();
    let actions = if d.done() {
        // Not «закрыт» where the person still changes it.
        let state = if s.edits_done() { "done" } else { "done_state" };
        let words = s.parts().done_line(s, look).unwrap_or_else(|| look.tr(state));
        let words = text(words).font(ty.small_strong).color(look.accent).wrap().shrink();
        left.insert(0, words.key("done-line"));
        after(s, look)
    } else {
        left.extend(instructions::left(s, look));
        before(s, look)
    };
    let mut strip = row()
        .key("footer-strip")
        .w_full()
        .flex_wrap()
        .justify_end()
        .items_center()
        .gap(space.inline);
    if !left.is_empty() {
        let left = row()
            .key("footer-left")
            .shrink()
            .gap(space.footer)
            .items_center()
            .children(left);
        // The room between takes no part in the wrap: the buttons go down only when they do not fit.
        strip = strip.child(left).child(el().grow(1.0));
    }
    let actions = row()
        .key("footer-actions")
        .gap(space.inline)
        .items_center()
        .children(actions);
    let why = s.finishing.error.as_ref().map(|why| {
        text(why)
            .font(ty.small)
            .color(look.holds)
            .wrap()
            .w_full()
            .key("done-error")
    });
    col()
        .key("footer")
        .w_full()
        .gap(space.lines)
        .px(space.page)
        .py(space.footer)
        .fill(k.c.bg_base)
        .border_sides([0.5, 0.0, 0.0, 0.0], k.c.border_weak)
        .children(why)
        .child(strip.child(actions))
}

/// What is left and the way to it, or the way to the tasks; then Done.
fn before(s: &Window, look: Look) -> Vec<El> {
    let k = look.k;
    let mut out = Vec::new();
    let rows = rows(s, look);
    let ready = s.snap.readiness.ready();
    if s.snap.readiness.empty {
        let words = text(look.tr("footer_empty"))
            .font(look.page.text.small)
            .color(k.c.text_muted);
        out.push(words.key("footer-empty"));
    } else if !rows.is_empty() {
        out.push(remaining(s, &rows, look));
        if s.nav.can.attention {
            let next = button(look.tr("next"), false)
                .help(format!("{} ⇧⌘J", look.tr("next_help")))
                .on_press(|s: &mut Window, tx: &mut Tx| s.next_attention(tx))
                .build(k);
            out.push(control(next, look).key("nav-next"));
        }
    } else if ready && s.offers_tasks() {
        let both = button(look.tr("done_tasks"), false)
            .help(look.tr("done_tasks_help"))
            .on_press(|s: &mut Window| s.press_done(true))
            .build(k);
        out.push(control(both, look).key("done-tasks"));
    }
    let look = Look {
        filled: s.motion.at(Effect::Fill, "").unwrap_or(1.0),
        ..look
    };
    out.push(s.parts().action(s, look).unwrap_or_else(|| {
        // Where the host has the way to what waits, the button leads to what holds Done.
        let leads = !ready && s.nav.can.attention;
        let mut b = done_button(format!("{} ⌘D", look.tr("done")), ready, look).disabled(!ready && !leads);
        if leads {
            b = b.help(look.tr("done_held"));
        }
        b.press_on_return(s.nav.can.attention)
            .on_press(|s: &mut Window, tx: &mut Tx| match s.snap.readiness.ready() {
                true => s.press_done(false),
                false => s.finish(tx),
            })
            .build(k)
            .key("done")
    }));
    out
}

/// After Done: the tasks, and the way back unless the person changes the document as it is.
fn after(s: &Window, look: Look) -> Vec<El> {
    let reopen = || {
        button(look.tr("reopen"), false)
            .on_press(|s: &mut Window| {
                s.op(folio_core::Kind::Reopen, None);
            })
            .build(look.k)
            .key("reopen")
    };
    let action = s.parts().action(s, look);
    let action = action.or_else(|| (!s.edits_done()).then(reopen));
    tasks::button(s, look).into_iter().chain(action).collect()
}

/// «Осталось N»: a press opens the list above it.
fn remaining(s: &Window, rows: &[Row], look: Look) -> El {
    let open = s.nav.remaining.is_some();
    let theirs = rows.iter().all(|r| r.agent);
    let key = if theirs { "remaining_agent" } else { "remaining" };
    let words = look.tf(key, &[("n", &rows.len().to_string())]);
    let sign = if open { &icons::DOWN } else { &icons::UP };
    let b = match s.motion.at(Effect::Count, "") {
        // The words keep their place: only the digits that differ go down, or up.
        Some(part) => {
            let (was, now, words) = (s.motion.seen.left.get(), rows.len(), words.clone());
            button(words.clone(), open).label_with(move |font, ink| count::rolling(&words, was, now, part, font, ink))
        }
        None => button(words, open),
    };
    let b = b
        .leading(dot(theirs, look))
        .trailing(icons::ic(sign, 12.0, look.k.c.text_muted))
        .expanded(open)
        .on_press(|s: &mut Window, tx: &mut Tx| s.toggle_remaining(tx))
        .build(look.k);
    control(b, look).key("remaining")
}

/// The list over the page, above its button. It stays while the person goes from place to place.
pub fn list(s: &Window, look: Look, (w, h): (f32, f32)) -> Option<El> {
    s.nav.remaining.as_ref()?;
    let rows = rows(s, look);
    if rows.is_empty() || s.snap.document.done() {
        return None;
    }
    let k = look.k;
    Some(
        col()
            .key("remaining-list")
            .anchored_fit("remaining", Side::Top, Align::End, 6.0)
            .w((look.page.text.small.size * LIST / 13.0).min(w - 2.0 * EDGE))
            .max_h((h * LIST_PART).min(LIST_HEIGHT))
            .min_h(0.0)
            .padding(6.0)
            .gap(1.0)
            .radius(11.0)
            .fill(k.c.surface_raised_base)
            .border(1.0, k.c.border_weak)
            .shadow(6.0, 24.0, k.c.text_strong.alpha(if look.dark() { 0.0 } else { 0.16 }))
            .label(look.tr("remaining_list"))
            .scroll(rune::ScrollSpec::default())
            .scroll_margin(6.0)
            .on_escape(|s: &mut Window, tx: &mut Tx| s.escape(tx))
            .children(rows.iter().map(|r| line(s, r, look))),
    )
}

/// One thing that holds Done: whom it waits for, its name, and why. A press leads there.
fn line(s: &Window, r: &Row, look: Look) -> El {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let here = s.came_to() == Some(&r.target);
    let who = look.tr(if r.agent { "agent" } else { "you" });
    let name = label(&r.name).font(ty.small).color(k.c.text_strong);
    let e = row()
        .key(row_key(&s.snap.document, &r.target))
        .w_full()
        .gap(space.apart)
        .items_center()
        .px(8.0)
        .py(5.0)
        .radius(7.0)
        .label(format!("{}: {} · {who}", r.name, r.why))
        .help(r.name.clone())
        .child(dot(r.agent, look))
        .child(name.truncate().grow(1.0).min_w(0.0))
        .child(label(&r.why).font(ty.note).color(k.c.text_muted));
    if !s.nav.can.attention {
        return e;
    }
    let e = if here {
        e.fill(look.fill()).a11y_selected(true)
    } else {
        e
    };
    let target = r.target.clone();
    let e = e
        .cursor(rune::Cursor::Pointer)
        .on_press(move |s: &mut Window, tx: &mut Tx| s.go(target.clone(), tx));
    control(e, look).focus_ring(2.0, 0.0, look.accent)
}
