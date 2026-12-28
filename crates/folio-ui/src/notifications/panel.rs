//! The button in the window's bar and the panel with the modes.

use rune::{El, Key, KeyEvent, Tx, col, row};
use rune_kit::{RadioGroup, RadioItem};

use super::{NotificationMode, NotificationTrouble};
use crate::call::small;
use crate::icons;
use crate::look::Look;
use crate::panels::{control, sign};
use crate::say::text;
use crate::win::Window;

/// The words of a mode: its name, and what comes in it.
fn words(m: NotificationMode) -> (&'static str, &'static str) {
    match m {
        NotificationMode::All => ("notify_all", "notify_all_note"),
        NotificationMode::Needed => ("notify_needed", "notify_needed_note"),
        NotificationMode::Nothing => ("notify_nothing", "notify_nothing_note"),
    }
}

/// The button, where the host has notifications.
pub(crate) fn button(s: &Window, look: Look) -> Option<El> {
    let mode = s.notification_mode()?;
    let icon = match mode {
        NotificationMode::Nothing => &icons::BELL_OFF,
        _ => &icons::BELL,
    };
    let help = format!("{}: {}", look.tr("notify"), look.tr(words(mode).0));
    Some(sign("notify", icon, help, look, |s: &mut Window| {
        s.toggle_notifications()
    }))
}

pub(crate) fn panel(s: &Window, look: Look) -> Option<El> {
    let w = s.notifications.watch.as_ref().filter(|w| w.open)?;
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let line = |words: String, key: &str| text(words).font(ty.small).color(look.holds).wrap().key(key);
    let mut group = RadioGroup::new().key("notify-modes").label(look.tr("notify"));
    for m in NotificationMode::EVERY {
        let (name, note) = words(m);
        let item = RadioItem::new(look.tr(name), w.mode == m)
            .key(format!("notify-{}", m.code()))
            .description(look.tr(note))
            .on_select(move |s: &mut Window| s.set_notification_mode(m));
        group = group.item(item);
    }
    let trouble = w.trouble.filter(|_| w.mode != NotificationMode::Nothing);
    let why = trouble.map(|t| match t {
        NotificationTrouble::Denied => line(look.tr("notify_denied"), "notify-denied"),
        NotificationTrouble::Unavailable => line(look.tr("notify_unavailable"), "notify-unavailable"),
    });
    let settings = (trouble == Some(NotificationTrouble::Denied) && w.desk.has_settings()).then(|| {
        let b = small(look.tr("notify_settings"), "notify-settings".into(), look, |s| {
            if let Some(w) = &s.notifications.watch {
                w.desk.open_settings();
            }
        });
        control(b, look)
    });
    let close = small(look.tr("call_close"), "notify-close".into(), look, |s| {
        s.toggle_notifications()
    });
    let error = |e: &String| line(look.tf("notify_not_kept", &[("what", e)]), "notify-error");
    let buttons = row().gap(space.inline).items_center().children(settings);
    Some(
        col()
            .key("notify-panel")
            .w_full()
            .gap(space.lines)
            .px(space.page)
            .py(space.footer)
            .fill(k.c.bg_base)
            .border_sides([0.5, 0.0, 0.0, 0.0], k.c.border_weak)
            .on_key(|s: &mut Window, ev: &KeyEvent, _: &mut Tx| {
                let close = ev.key == Key::Escape;
                if close {
                    s.toggle_notifications();
                }
                close
            })
            .child(group.build(k))
            .children(why)
            .children(w.error.as_ref().map(error))
            .child(buttons.child(control(close, look))),
    )
}
