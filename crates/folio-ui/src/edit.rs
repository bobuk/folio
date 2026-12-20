//! The person's own words in place (ported from CM.app's `draft/blocks.rs` and `pick.rs`): a
//! double click on a text block's words opens its editor, «Свой вариант…» under a decision's
//! options opens the field of an own answer. ⌘Enter or «Сохранить» sends Edit or Own on the
//! version the field was opened on; Esc or «Отмена» closes it. When the block changed
//! meanwhile, the field stays with the typed words, the block's new words show above it, and a
//! second save writes over them.

use folio_core::{ContentVersion, Error, Kind};
use rune::{El, Key, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Markdown, MarkdownStyle};

use crate::look::{Look, field};
use crate::texts;
use crate::win::Window;

/// What a field writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writes {
    /// The words of a text block (Op Edit).
    Text,
    /// The own answer of a decision (Op Own).
    Own,
}

impl Writes {
    /// The prefix of the field's keys: `edit-field`, `own-save`, …
    pub fn key(self) -> &'static str {
        match self {
            Writes::Text => "edit",
            Writes::Own => "own",
        }
    }
}

/// A field of the person's own words on one block.
pub struct Editor {
    pub block: String,
    pub writes: Writes,
    /// The block's version when the field opened (or when the person saw it had changed).
    pub base: ContentVersion,
    /// The words the field opened with.
    pub start: String,
    pub edit: TextEdit,
    /// The block changed after the field opened: its new words show above the field.
    pub stale: bool,
}

impl Window {
    /// Opens the field of `writes` on block `id` with its words now. A question with typed words
    /// stays and nothing opens; an empty one closes.
    pub fn open_editor(&mut self, id: &str, writes: Writes, tx: &mut Tx) -> bool {
        if self.composer.as_ref().is_some_and(|c| !c.edit.text.trim().is_empty()) {
            return false;
        }
        let Some(b) = self.snap.document.block(id) else {
            return false;
        };
        let start = match (writes, b.content.decision()) {
            (Writes::Text, None) => b.text(),
            (Writes::Own, Some(d)) => d.own.clone().unwrap_or_default(),
            _ => return false,
        };
        self.composer = None;
        tx.clear_text_selection();
        self.editor = Some(Editor {
            block: id.to_owned(),
            writes,
            base: b.content_version(),
            edit: TextEdit::new(&start),
            start,
            stale: false,
        });
        tx.focus(format!("{}-field", writes.key()), false);
        true
    }

    /// The open field's text (the field's edit handler).
    pub fn editor_field(&mut self) -> &mut TextEdit {
        match self.editor.as_mut() {
            Some(e) => &mut e.edit,
            None => &mut self.scratch,
        }
    }

    /// Sends the field: Edit or Own on its base. An empty field sends nothing. A stale base
    /// keeps the field and its words, shows the block's new words, and takes the new version as
    /// the base of the next save.
    pub fn save_editor(&mut self) {
        let Some(e) = self.editor.take() else { return };
        let text = e.edit.text.trim().to_owned();
        if text.is_empty() {
            self.editor = Some(e);
            return;
        }
        let (block, base) = (e.block.clone(), Some(e.base));
        let kind = match e.writes {
            Writes::Text => Kind::Edit { block, base, text },
            Writes::Own => Kind::Own { block, text, base },
        };
        match self.op_result(kind, Some(e.block.clone())) {
            Ok(()) => {}
            Err(Error::Stale { .. }) => {
                let base = self.snap.document.block(&e.block).map(|b| b.content_version());
                self.error = Some(crate::win::Shown {
                    at: Some(e.block.clone()),
                    text: texts::t(self.lang(), "edit_stale").to_owned(),
                });
                self.editor = Some(Editor {
                    base: base.unwrap_or(e.base),
                    stale: true,
                    ..e
                });
            }
            Err(_) => self.editor = Some(e),
        }
    }

    pub fn close_editor(&mut self) {
        if self.editor.take().is_some() {
            self.error = self.error.take().filter(|e| e.at.is_none());
        }
    }

    /// The open field of block `id` with `writes`.
    pub fn editor_on(&self, id: &str, writes: Writes) -> Option<&Editor> {
        self.editor.as_ref().filter(|e| e.block == id && e.writes == writes)
    }
}

/// The field: the block's new words when it changed meanwhile, the field (⌘Enter saves, Esc
/// closes), the refusal, «Сохранить» and «Отмена».
pub fn editor(s: &Window, e: &Editor, now: Option<String>, look: Look) -> El {
    let k = look.k;
    let what = e.writes.key();
    let mut c = col().key(format!("{what}-{}", e.block)).w_full().gap(6.0);
    if e.stale
        && let Some(now) = now
    {
        let style = MarkdownStyle::from_kit(k).body_font(k.ty.small).text(k.c.text_muted);
        c = c.child(
            col()
                .key(format!("{what}-now"))
                .w_full()
                .gap(4.0)
                .padding(8.0)
                .radius(6.0)
                .fill(k.c.layer_01)
                .child(
                    text(look.tr("edit_now"))
                        .font(k.ty.text_xsmall_medium)
                        .color(look.holds),
                )
                .child(Markdown::new(now).style(style).build(k).w_full()),
        );
    }
    c = c.child(
        field(&e.edit, k.ty.body, "", look)
            .key(format!("{what}-field"))
            .w_full()
            .min_h(64.0)
            .label(look.tr(&format!("{what}_label")))
            .on_edit(|s: &mut Window| s.editor_field())
            .on_submit(|s: &mut Window, _| s.save_editor())
            .on_key(|s: &mut Window, key, _| {
                if key.key == Key::Enter && key.mods.cmd {
                    s.save_editor();
                    return true;
                }
                if key.key == Key::Escape {
                    s.close_editor();
                    return true;
                }
                false
            }),
    );
    if let Some(err) = s.error.as_ref().filter(|x| x.at.as_deref() == Some(&e.block)) {
        c = c.child(
            text(&err.text)
                .font(k.ty.text_xsmall)
                .color(look.holds)
                .wrap()
                .key(format!("{what}-error")),
        );
    }
    c.child(
        row()
            .gap(6.0)
            .child(
                Button::new(format!("{} ⌘↵", look.tr("save")))
                    .variant(ButtonVariant::Neutral)
                    .on_press(|s: &mut Window| s.save_editor())
                    .build(k)
                    .key(format!("{what}-save")),
            )
            .child(
                Button::new(look.tr("cancel"))
                    .variant(ButtonVariant::Ghost)
                    .on_press(|s: &mut Window| s.close_editor())
                    .build(k)
                    .key(format!("{what}-cancel")),
            ),
    )
}
