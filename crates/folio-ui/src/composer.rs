//! A question on a selection (SPEC §7, ported from CM.app's `draft/comments.rs`): select words
//! of a block and a small composer opens at the selection with the quote; the quote stays
//! painted while the question is written; ⌘Enter sends an Ask on the block's source characters
//! ([`crate::anchor`]).

use folio_core::{Anchor, Document};
use rune::{Align, Cx, El, Key, SelectionChange, Side, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant};

use crate::blocks::WORDS;
use crate::look::{Look, field};
use crate::win::{Composer, Window};

/// Before the view: keep the last selection box, and paint the quote being asked about.
pub fn track_selection(s: &Window, cx: &mut Cx<Window>) {
    match s.composer.as_ref().and_then(|c| c.mark.clone()) {
        None => {
            if let Some(r) = cx.selection_rects().last().copied() {
                s.last_rect.set(Some(r));
            }
        }
        Some(mark) => cx.mark_texts([mark]),
    }
}

/// The block a selected text is in, and the number of the drawn text when its key names it:
/// the path is `md-<block>/b<n>/…`.
fn block_of(path: &str, d: &Document) -> Option<(String, Option<usize>)> {
    let mut parts = path.split('/');
    let block = parts.find_map(|p| p.strip_prefix(WORDS).filter(|id| d.block(id).is_some()))?;
    let hint = parts
        .next()
        .and_then(|p| p.strip_prefix('b'))
        .and_then(|n| n.parse().ok());
    Some((block.to_owned(), hint))
}

/// A finished selection in one block opens the composer on its source characters.
pub fn take_selection(s: &mut Window, c: &SelectionChange, tx: &mut Tx) {
    if c.dragging() || s.composer.as_ref().is_some_and(|c| !c.edit.text.trim().is_empty()) {
        return;
    }
    let Some(sel) = c.selection() else { return };
    let d = &s.snap.document;
    let picked: Vec<_> = sel.texts().iter().filter(|t| t.is_selected()).collect();
    let Some(first) = picked.first() else { return };
    let Some((block, hint)) = block_of(first.path(), d) else {
        return;
    };
    // The word a double click selects, when the click opened the block's editor.
    if s.editor.as_ref().is_some_and(|e| e.block == block) {
        return;
    }
    let mine: Vec<_> = picked
        .iter()
        .filter(|t| block_of(t.path(), d).is_some_and(|(b, _)| b == block))
        .collect();
    let quote = mine
        .iter()
        .map(|t| t.text())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned();
    if quote.is_empty() {
        return;
    }
    let Some(full) = d.block(&block).map(|b| b.text()) else {
        return;
    };
    let at = if mine.len() == 1 {
        crate::anchor::source(&full, hint, first.text(), first.range(), &quote)
    } else {
        crate::anchor::source(&full, None, "", 0..0, &quote)
    };
    let anchor = at
        .and_then(|r| Anchor::capture(&block, &full, r.start, r.end))
        .unwrap_or_else(|| Anchor::whole(&block));
    s.composer = Some(Composer {
        block,
        anchor,
        mark: Some(first.mark()),
        rect: s.last_rect.get(),
        edit: TextEdit::new(""),
    });
    tx.clear_text_selection();
    tx.focus("ask-field", false);
}

/// The composer at the selection, over the text: under it from its left edge, and where the
/// window has no room there, above it or moved left, so that all of it shows.
pub fn floating(s: &Window, look: Look) -> Option<El> {
    let c = s.composer.as_ref()?;
    let at = c.rect?;
    Some(
        card(c, look)
            .key("ask-pop")
            .anchored_rect(at, Side::Bottom, Align::Start, 6.0),
    )
}

/// The composer: the quote, the field (⌘Enter sends, Esc closes), Send and Cancel.
pub fn card(c: &Composer, look: Look) -> El {
    let k = look.k;
    let quote = if c.anchor.is_whole_block() {
        look.tr("whole_block")
    } else {
        format!("«{}»", c.anchor.quote)
    };
    col()
        .w(340.0)
        .gap(8.0)
        .padding(12.0)
        .radius(10.0)
        .fill(k.c.surface_raised_base)
        .border(1.0, k.c.border_weak)
        .child(
            text(quote)
                .font(k.ty.text_xsmall)
                .color(k.c.text_muted)
                .wrap()
                .max_lines(3),
        )
        .child(
            field(&c.edit, k.ty.body, look.tr("ask_hint"), look)
                .key("ask-field")
                .w_full()
                .min_h(64.0)
                .label(look.tr("ask_label"))
                .on_edit(|s: &mut Window| s.field(None))
                .on_submit(|s: &mut Window, _| s.send_ask())
                .on_key(|s: &mut Window, key, _| {
                    if key.key == Key::Enter && key.mods.cmd {
                        s.send_ask();
                        return true;
                    }
                    if key.key == Key::Escape {
                        s.composer = None;
                        return true;
                    }
                    false
                }),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(
                    Button::new(look.tr("send"))
                        .variant(ButtonVariant::Neutral)
                        .on_press(|s: &mut Window| s.send_ask())
                        .build(k)
                        .key("ask-send"),
                )
                .child(
                    Button::new(look.tr("cancel"))
                        .variant(ButtonVariant::Ghost)
                        .on_press(|s: &mut Window| s.composer = None)
                        .build(k)
                        .key("ask-cancel"),
                ),
        )
}
