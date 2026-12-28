//! How the sharing looks.

use rune::{El, Key, ScrollSpec, Tx, col, el, row};

use super::{Device, Helper, Invitation, Invited, Share, ShareAct, ShareError, Sharing};
use crate::call::small;
use crate::icons;
use crate::look::{Look, field};
use crate::panels::{control, sign};
use crate::say::text;
use crate::win::Window;

/// The button in the window's bar; a dot on it says that devices may open the document.
pub(crate) fn button(s: &Window, look: Look) -> Option<El> {
    let share = s.share.as_ref()?;
    let on = share.view.as_ref().is_ok_and(|v| v.on);
    let words = look.tr(if on { "share_is_on" } else { "share" });
    let b = sign("share", &icons::SHARE, words, look, |s: &mut Window| s.toggle_share());
    let dot = on.then(|| el().size(6.0, 6.0).radius(3.0).fill(look.accent).key("share-on"));
    Some(row().items_center().gap(2.0).child(b).children(dot))
}

fn helper_words(h: Helper) -> &'static str {
    match h {
        Helper::Stopped => "share_stopped",
        Helper::Starting => "share_starting",
        Helper::Connecting => "share_connecting",
        Helper::Connected => "share_connected",
        Helper::Lost => "share_lost",
    }
}

fn line(words: String, key: impl Into<String>, look: Look) -> El {
    let t = text(words).font(look.page.text.small).color(look.k.c.text_base);
    t.wrap().key(key.into())
}

fn muted(words: String, key: impl Into<String>, look: Look) -> El {
    line(words, key, look).color(look.k.c.text_muted)
}

fn press(words: &str, key: impl Into<String>, look: Look, act: ShareAct) -> El {
    let b = small(look.tr(words), key.into(), look, move |s| s.share_act(&act));
    control(b, look)
}

/// Words on the left, a button on the right.
fn beside(words: El, button: El, look: Look) -> El {
    let words = words.grow(1.0).min_w(0.0);
    row()
        .w_full()
        .gap(look.page.space.inline)
        .items_center()
        .child(words)
        .child(button)
}

/// The panel over the line of the agent, in a window of any `height`.
pub(crate) fn panel(s: &Window, look: Look, height: f32) -> Option<El> {
    let share = s.share.as_ref().filter(|s| s.open)?;
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let title = text(look.tr("share"))
        .font(ty.small_strong)
        .color(k.c.text_strong)
        .key("share-title");
    let close = small(look.tr("undo_close"), "share-close".into(), look, |s| {
        s.close_share();
    });
    let mut c = col()
        .key("share-body")
        .w_full()
        .gap(space.block)
        .max_h((height - 260.0).clamp(140.0, 560.0))
        .scroll(ScrollSpec::default());
    match &share.view {
        Err(why) => c = c.child(line(why.clone(), "share-broken", look).color(look.holds)),
        Ok(v) => {
            c = c.child(service(share, v, look));
            if let Some(e) = &share.error {
                c = c.child(line(error_words(e, look), "share-error", look).color(look.holds));
            }
            if v.address.is_some() {
                c = c.child(document(s, share, v, look));
            }
            if !v.devices.is_empty() {
                let head = muted(look.tr("share_devices"), "share-devices", look);
                let all = v.devices.iter().map(|d| device(d, look));
                c = c.child(col().w_full().gap(space.lines).child(head).children(all));
            }
            c = c.children(everything(v, look));
        }
    }
    let panel = col()
        .key("share-panel")
        .w_full()
        .gap(space.lines)
        .px(space.page)
        .py(space.footer)
        .fill(k.c.bg_base)
        .border_sides([0.5, 0.0, 0.0, 0.0], k.c.border_weak);
    Some(panel.child(beside(title, control(close, look), look)).child(c))
}

fn error_words(e: &ShareError, look: Look) -> String {
    match e {
        ShareError::NoAddress => look.tr("share_no_address"),
        ShareError::BadAddress => look.tr("share_bad_address"),
        ShareError::Other(why) => why.clone(),
    }
}

/// The address of the service and what the helper does.
fn service(share: &Share, v: &Sharing, look: Look) -> El {
    let space = &look.page.space;
    let c = col().w_full().gap(space.lines);
    let empty = rune::TextEdit::new("");
    let written = share.address.as_ref().or(v.address.is_none().then_some(&empty));
    let c = match (written, &v.address) {
        (Some(e), _) => {
            let input = field(e, look.page.text.body, "wss://", look)
                .key("share-address-field")
                .grow(1.0)
                .min_w(0.0)
                .label(look.tr("share_address"))
                .on_edit(|s: &mut Window| s.address_field())
                .on_input_key(|s: &mut Window, key, _| match key.key {
                    Key::Enter => {
                        s.save_address();
                        true
                    }
                    _ => false,
                });
            let save = small(look.tr("save"), "share-address-save".into(), look, |s| s.save_address());
            c.child(muted(look.tr("share_address_ask"), "share-address-ask", look))
                .child(
                    row()
                        .w_full()
                        .gap(space.inline)
                        .items_center()
                        .child(input)
                        .child(control(save, look)),
                )
        }
        (None, address) => {
            let words = look.tf("share_service", &[("what", address.as_deref().unwrap_or_default())]);
            let change = small(look.tr("own_edit"), "share-address-edit".into(), look, |s| {
                s.write_address()
            });
            c.child(beside(line(words, "share-address", look), control(change, look), look))
        }
    };
    let status = line(look.tr(helper_words(v.helper)), "share-helper", look);
    let status = match v.helper {
        Helper::Lost => status.color(look.holds),
        _ => status,
    };
    let problem = v
        .problem
        .clone()
        .map(|p| line(p, "share-problem", look).color(look.holds));
    c.child(status).children(problem)
}

/// This document: whether it is open, its invitations.
fn document(s: &Window, share: &Share, v: &Sharing, look: Look) -> El {
    let space = &look.page.space;
    let mut c = col().w_full().gap(space.lines);
    if !v.on {
        let words = line(look.tr("share_off_now"), "share-state", look);
        return c.child(beside(
            words,
            press("share_turn_on", "share-turn-on", look, ShareAct::On),
            look,
        ));
    }
    let words = line(look.tr("share_on_now"), "share-state", look);
    c = c.child(beside(
        words,
        press("share_turn_off", "share-turn-off", look, ShareAct::Off),
        look,
    ));
    if let Some((i, picture)) = &share.shown {
        c = c.child(invitation(s, share, i, picture, look));
    } else {
        let ask = small(look.tr("share_invite"), "share-invite".into(), look, |s| {
            s.invite_device()
        });
        c = c.child(row().child(control(ask, look)));
    }
    let shown = share.shown.as_ref().map(|(i, _)| i.id.as_str());
    let others = v.invited.iter().filter(|i| Some(i.id.as_str()) != shown);
    c.children(others.map(|i| {
        let words = look.tf("share_open_code", &[("n", &minutes(s, i))]);
        let cancel = press(
            "share_cancel",
            format!("share-cancel-{}", i.id),
            look,
            ShareAct::Cancel(i.id.clone()),
        );
        beside(muted(words, format!("share-code-{}", i.id), look), cancel, look)
    }))
}

/// The minutes an invitation has left, the one that runs counted whole.
fn minutes(s: &Window, i: &Invited) -> String {
    ((i.expires - s.now).max(0) as u64).div_ceil(60).to_string()
}

/// The code with spaces, so it breaks into lines in a narrow window. A code may have them: whoever
/// selects it by hand gets a code that works. «Copy» gives it with none.
fn in_groups(code: &str) -> String {
    let all: Vec<char> = code.chars().collect();
    let groups = all.chunks(8).map(|c| c.iter().collect::<String>());
    groups.collect::<Vec<_>>().join(" ")
}

fn invitation(s: &Window, share: &Share, i: &Invitation, picture: &rune::Pixels, look: Look) -> El {
    let space = &look.page.space;
    let side = ((i.qr.len() + 2 * super::QUIET) * super::MODULE) as f32;
    let qr = el()
        .key("share-qr")
        .role("image")
        .label(look.tr("share_qr"))
        .size(side, side)
        .pixels(picture);
    let left = Invited {
        id: i.id.clone(),
        expires: i.expires,
    };
    let code = text(in_groups(&i.code))
        .font(look.page.text.small)
        .color(look.k.c.text_strong)
        .wrap()
        .selectable(true)
        .key("share-code");
    let copy = look.tr(if share.copied { "share_copied" } else { "share_copy" });
    let copy = rune_kit::Button::new(copy)
        .variant(rune_kit::ButtonVariant::Neutral)
        .control_size(rune_kit::ControlSize::Small)
        .on_press(|s: &mut Window, tx: &mut Tx| s.copy_code(tx))
        .build(look.k)
        .key("share-copy");
    let cancel = press("share_cancel", "share-cancel", look, ShareAct::Cancel(i.id.clone()));
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(space.lines)
        .child(line(
            look.tf("share_scan", &[("n", &minutes(s, &left))]),
            "share-scan",
            look,
        ))
        .child(code)
        .child(
            row()
                .gap(space.inline)
                .items_center()
                .child(control(copy, look))
                .child(cancel),
        )
        .child(muted(look.tr("share_secret"), "share-secret", look));
    row().w_full().gap(space.block).items_start().child(qr).child(words)
}

/// A device by the name it gave itself and the start of its id, which nobody can choose.
fn device(d: &Device, look: Look) -> El {
    let state = match (d.documents, d.connected) {
        (0, _) => look.tr("share_no_access"),
        (_, true) => look.tr("share_there"),
        _ => look.tr("share_away"),
    };
    let id: String = d.id.chars().take(8).collect();
    let mut words = format!("{} ({}) · {id} · {state}", d.name, d.kind);
    if d.documents > 0 && !d.here {
        words = format!("{words} · {}", look.tr("share_elsewhere"));
    }
    let key = format!("share-device-{}", d.id);
    if d.documents == 0 {
        return muted(words, key, look);
    }
    let revoke = press(
        "share_revoke",
        format!("share-revoke-{}", d.id),
        look,
        ShareAct::Revoke(d.id.clone()),
    );
    beside(line(words, key, look), revoke, look)
}

/// What goes for all documents at once.
fn everything(v: &Sharing, look: Look) -> Option<El> {
    let space = &look.page.space;
    let on = v.on || !v.others.is_empty();
    if !on && v.helper == Helper::Stopped {
        return None;
    }
    let mut c = col().w_full().gap(space.lines);
    if !v.others.is_empty() {
        let words = look.tf("share_others", &[("what", &v.others.join(", "))]);
        c = c.child(muted(words, "share-others", look));
    }
    let off = on.then(|| press("share_off_all", "share-off-all", look, ShareAct::OffAll));
    let stop = press("share_stop", "share-stop", look, ShareAct::Stop);
    Some(c.child(row().w_full().flex_wrap().gap(space.inline).children(off).child(stop)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts;

    #[test]
    fn every_state_of_the_helper_has_words_in_every_language() {
        let all = [
            Helper::Stopped,
            Helper::Starting,
            Helper::Connecting,
            Helper::Connected,
            Helper::Lost,
        ];
        for lang in [texts::Lang::Ru, texts::Lang::En, texts::Lang::Uk] {
            for h in all {
                assert_ne!(texts::t(lang, helper_words(h)), helper_words(h));
            }
        }
    }
}
