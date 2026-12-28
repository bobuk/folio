//! «Сохранить чистую копию» (SPEC §9.1): a button in the window's bar, and a panel that asks what
//! else to put into the copy. The person chooses a new file in the system's dialog, which starts
//! where the host says ([`crate::Host::clean_copy`]); the host makes and writes the copy.

use std::path::PathBuf;

use folio_core::markdown::Include;
use rune::{El, FileDialogOptions, Key, KeyEvent, Tx, col, row};
use rune_kit::Checkbox;

use crate::call::small;
use crate::icons;
use crate::look::{Look, main_button};
use crate::panels::{control, sign};
use crate::say::text;
use crate::win::Window;

/// The open panel.
#[derive(Default)]
pub(crate) struct Saving {
    with: Include,
    /// The system's dialog is open.
    choosing: bool,
    /// How the last save ended: where the copy is, or why there is none.
    said: Option<Result<PathBuf, String>>,
}

impl Window {
    /// Opens the panel, or closes it.
    fn press_copy(&mut self) {
        self.ordinary.saving = match self.ordinary.saving {
            Some(_) => None,
            None => Some(Saving::default()),
        };
    }

    /// Asks for the new file; nothing is written until the person chose one.
    fn choose_copy(&mut self, look: Look, tx: &mut Tx) {
        let (Some(p), Some(to)) = (&mut self.ordinary.saving, self.host.clean_copy()) else {
            return;
        };
        if std::mem::replace(&mut p.choosing, true) {
            return;
        }
        p.said = None;
        let with = p.with;
        let options = FileDialogOptions {
            title: look.tr("copy_title"),
            directory: to.parent().map(PathBuf::from),
            file_name: to.file_name().map(|n| n.to_string_lossy().into_owned()),
            filters: vec![("Markdown".into(), vec!["md".into(), "markdown".into()])],
            confirm_label: Some(look.tr("copy_save")),
            ..FileDialogOptions::default()
        };
        tx.save_file(options, move |s: &mut Window, chosen, _| {
            let said = match chosen {
                Ok(None) => None,
                Ok(Some(to)) => Some(s.host.save_clean_copy(&to, with).map(|()| to)),
                Err(e) => Some(Err(e.to_string())),
            };
            // The panel may be closed by now; how it ended is said all the same.
            let p = s.ordinary.saving.get_or_insert_with(|| Saving {
                with,
                ..Saving::default()
            });
            (p.choosing, p.said) = (false, said);
        });
    }
}

/// The button in the window's bar, where the host saves copies.
pub(crate) fn button(s: &Window, look: Look) -> Option<El> {
    s.ordinary.copies.then(|| {
        sign(
            "clean-copy",
            &icons::COPY,
            look.tr("copy_title"),
            look,
            |s: &mut Window| s.press_copy(),
        )
    })
}

/// What goes into the copy, the way to the dialog, and how the save ended.
pub(crate) fn panel(s: &Window, look: Look) -> Option<El> {
    let p = s.ordinary.saving.as_ref()?;
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let line = |words: String, key: &str| text(words).font(ty.small).color(k.c.text_base).wrap().key(key);
    let toggle = |on: bool, words: &str, key: &str, set: fn(&mut Include)| {
        Checkbox::new(on)
            .label(look.tr(words))
            .wrap()
            .on_toggle(move |s: &mut Window| {
                if let Some(p) = &mut s.ordinary.saving {
                    set(&mut p.with);
                    p.said = None;
                }
            })
            .build(k)
            .key(key)
    };
    let save = main_button(look.tr("copy_choose"), look)
        .disabled(p.choosing)
        .on_press(move |s: &mut Window, tx: &mut Tx| s.choose_copy(look, tx))
        .build(k);
    let close = small(look.tr("call_close"), "copy-close".into(), look, |s| {
        s.ordinary.saving = None
    });
    let said = p.said.as_ref().map(|said| match said {
        Ok(to) => line(
            look.tf("copy_saved", &[("what", &to.display().to_string())]),
            "copy-saved",
        ),
        Err(why) => line(look.tf("copy_failed", &[("what", why)]), "copy-error").color(look.holds),
    });
    Some(
        col()
            .key("copy-panel")
            .w_full()
            .gap(space.lines)
            .px(space.page)
            .py(space.footer)
            .fill(k.c.bg_base)
            .border_sides([0.5, 0.0, 0.0, 0.0], k.c.border_weak)
            .on_key(|s: &mut Window, ev: &KeyEvent, _: &mut Tx| {
                let close = ev.key == Key::Escape;
                if close {
                    s.ordinary.saving = None;
                }
                close
            })
            .child(
                text(look.tr("copy_title"))
                    .font(ty.small_strong)
                    .color(k.c.text_strong)
                    .wrap()
                    .key("copy-title"),
            )
            .child(line(look.tr("copy_note"), "copy-note").color(k.c.text_muted))
            .child(toggle(p.with.options, "copy_options", "copy-options", |w| {
                w.options = !w.options
            }))
            .child(toggle(p.with.discussion, "copy_discussion", "copy-discussion", |w| {
                w.discussion = !w.discussion
            }))
            .children(said)
            .child(
                row()
                    .gap(space.inline)
                    .items_center()
                    .child(control(save, look).key("copy-choose"))
                    .child(control(close, look)),
            ),
    )
}
