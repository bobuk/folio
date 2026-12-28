//! The person's own words in place (ported from CM.app's `draft/blocks.rs` and `pick.rs`): a
//! double click on a text block's words opens its editor, «Свой вариант…» under a decision's
//! options opens the field of an own answer. ⌘Enter or «Сохранить» sends Edit or Own on the
//! version the field was opened on; Esc or «Отмена» closes it. When the block changed
//! meanwhile, the field stays with the typed words, the block's new words show above it (with
//! what it said before, when the host keeps unfinished input), and a second save writes over them.

use folio_core::{ContentVersion, Error, Kind};
use rune::{El, Key, TextEdit, Tx, col, row};
use rune_kit::{Button, ButtonVariant, Markdown, MarkdownStyle};

use crate::look::{Look, field, main_button};
use crate::say::text;
use crate::texts;
use crate::unfinished::{self, Place};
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
    /// The person was told that the block changed after the field opened: by a refused save, or
    /// as they opened words typed on an older version.
    pub stale: bool,
}

impl Window {
    /// Opens the field of `writes` on block `id` with its words now, or with what was typed there
    /// and kept, on the version it was typed on. A question being written closes when the host
    /// keeps its words; else it stays and nothing opens. An empty one closes.
    pub fn open_editor(&mut self, id: &str, writes: Writes, tx: &mut Tx) -> bool {
        if self.asking() && !self.kept.on || writes == Writes::Text && !self.ordinary.text_edits {
            return false;
        }
        self.close_ask();
        self.keep_typed();
        let Some(b) = self.snap.document.block(id) else {
            return false;
        };
        let now = b.content_version();
        let start = match (writes, b.content.decision()) {
            (Writes::Text, None) => b.text(),
            (Writes::Own, Some(d)) => d.own.clone().unwrap_or_default(),
            _ => return false,
        };
        let place = match writes {
            Writes::Text => Place::Edit(id.to_owned()),
            Writes::Own => Place::Own(id.to_owned()),
        };
        let kept = self.kept_or_new(place, &start).filter(|_| self.kept.on);
        tx.clear_text_selection();
        let (base, start, typed) = match &kept {
            Some(k) => (k.base, k.start.clone(), k.text.clone()),
            None => (now, start.clone(), start),
        };
        self.editor = Some(Editor {
            block: id.to_owned(),
            writes,
            base,
            edit: TextEdit::new(typed),
            start,
            stale: base != now,
        });
        self.kept.field = kept;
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
        self.keep_typed();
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
            Ok(()) => {
                if let Some(rec) = self.kept.field.take() {
                    self.forget(&rec.place);
                }
            }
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

    /// Closes the field; a host that keeps unfinished input has its words.
    pub fn close_editor(&mut self) {
        self.keep_typed();
        self.kept.field = None;
        if self.editor.take().is_some() {
            self.error = self.error.take().filter(|e| e.at.is_none());
        }
    }

    /// The open field of block `id` with `writes`.
    pub fn editor_on(&self, id: &str, writes: Writes) -> Option<&Editor> {
        self.editor.as_ref().filter(|e| e.block == id && e.writes == writes)
    }

    /// The block is not what it was when the field opened. It only shows: the base moves by a
    /// refused save alone, so a change seen in time is still written over by a second save.
    fn changed_under(&self, e: &Editor) -> bool {
        let now = self.snap.document.block(&e.block);
        e.stale || now.is_some_and(|b| b.content_version() != e.base)
    }
}

/// The field: when the block changed meanwhile, what it said and its new words (`now`: a
/// decision's are its own answer, its question and options stand above), the field (⌘Enter
/// saves, Esc closes), the refusal, «Сохранить» and «Отмена».
pub fn editor(s: &Window, e: &Editor, now: Option<String>, look: Look) -> El {
    let k = look.k;
    let (ty, space) = (&look.page.text, &look.page.space);
    let what = e.writes.key();
    let mut c = col().key(format!("{what}-{}", e.block)).w_full().gap(space.block);
    let changed = s.changed_under(e);
    if let Some(rec) = s.kept.field.as_ref().filter(|_| changed) {
        c = c.child(unfinished::was(rec, &format!("{what}-was"), look));
    }
    if let Some(now) = now.filter(|_| changed) {
        let style = MarkdownStyle::from_kit(k).body_font(ty.small).text(k.c.text_muted);
        c = c.child(
            look.page
                .suggestion
                .on(col().key(format!("{what}-now")).w_full().gap(space.lines))
                .child(text(look.tr("edit_now")).font(ty.note_strong).color(look.holds))
                .child(Markdown::new(now).style(style).build(k).w_full()),
        );
    }
    c = c.child(
        field(&e.edit, ty.body, "", look)
            .key(format!("{what}-field"))
            .w_full()
            .min_h(64.0)
            .label(look.tr(&format!("{what}_label")))
            .on_edit(|s: &mut Window| s.editor_field())
            .on_submit(|s: &mut Window, _| s.save_editor())
            .on_input_key(|s: &mut Window, key, _| {
                if key.key == Key::Enter && key.mods.cmd {
                    s.save_editor();
                    return true;
                }
                if key.key == Key::Escape && s.may_close(s.editor.as_ref().is_some_and(|e| e.edit.text != e.start)) {
                    s.close_editor();
                    return true;
                }
                false
            }),
    );
    if let Some(err) = s.error.as_ref().filter(|x| x.at.as_deref() == Some(&e.block)) {
        c = c.child(
            text(&err.text)
                .font(ty.note)
                .color(look.holds)
                .wrap()
                .key(format!("{what}-error")),
        );
    }
    let mut buttons = row()
        .gap(space.inline)
        .items_center()
        .child(
            main_button(format!("{} ⌘↵", look.tr("save")), look)
                .on_press(|s: &mut Window| s.save_editor())
                .build(k)
                .key(format!("{what}-save")),
        )
        .child(
            Button::new(look.tr(s.close_word()))
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut Window| s.close_editor())
                .build(k)
                .key(format!("{what}-cancel")),
        );
    if let Some(rec) = s.kept.typed(&s.kept.field) {
        buttons = buttons.child(unfinished::drop_button(&rec.place, format!("{what}-drop"), look));
    }
    c.child(buttons)
}
