//! A question on a selection (SPEC §7, ported from CM.app's `draft/comments.rs`): select words
//! of a block and a small composer opens at the selection with the quote. The selection stays, so
//! ⌘C copies it; the field takes the keyboard on a click or Tab. The quote stays painted while the
//! question is written; ⌘Enter sends an Ask on the block's source characters
//! ([`crate::anchor`]). A selection over several blocks only copies: a question is about one. Where
//! the host takes instructions, ⌘⇧I or a button makes it one.

use folio_core::{Anchor, Document};
use rune::{Align, Cx, El, Key, KeyEvent, SelectionChange, Side, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant};

use crate::blocks::WORDS;
use crate::instructions;
use crate::look::{Look, field, main_button};
use crate::unfinished;
use crate::win::{Composer, Window};

/// Before the view: keep the last selection box; with no selection, paint the quote being asked
/// about in its place.
pub fn track_selection(s: &Window, cx: &mut Cx<Window>) {
    if let Some(r) = cx.selection_rects().last().copied() {
        s.last_rect.set(Some(r));
    } else if let Some(mark) = s.composer.as_ref().and_then(|c| c.mark.clone()) {
        cx.mark_texts([mark]);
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

/// Closes a question a selection opened and nobody typed in.
pub fn close_untouched(s: &mut Window) {
    if s.composer.as_ref().is_some_and(|c| c.mark.is_some()) && !s.asking() {
        s.close_ask();
    }
}

/// A finished selection in one block opens the composer on its source characters. It takes
/// neither the selection nor the focus: the person may only want to copy.
pub fn take_selection(s: &mut Window, c: &SelectionChange, _: &mut Tx) {
    if c.dragging() {
        return;
    }
    let Some(sel) = c.selection() else {
        // A press elsewhere; one into the question itself takes the selection too.
        if !s.in_ask {
            close_untouched(s);
        }
        return;
    };
    // Typed words stay in their field, unless their block is gone and the host has them.
    let gone = |c: &Composer| s.kept.on && s.snap.document.block(&c.block).is_none();
    if s.composer.as_ref().is_some_and(gone) {
        s.close_ask();
    }
    if s.asking() {
        return;
    }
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
    // Over several blocks it only copies: a question on the first one would be about other words
    // than the person selected.
    if picked
        .iter()
        .any(|t| block_of(t.path(), d).is_none_or(|(b, _)| b != block))
    {
        close_untouched(s);
        return;
    }
    let quote = picked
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
    let at = if picked.len() == 1 {
        crate::anchor::source(&full, hint, first.text(), first.range(), &quote)
    } else {
        crate::anchor::source(&full, None, "", 0..0, &quote)
    };
    let anchor = at
        .and_then(|r| Anchor::capture(&block, &full, r.start, r.end))
        .unwrap_or_else(|| Anchor::whole(&block));
    s.open_ask(anchor, Some(first.mark()), s.last_rect.get());
}

/// While a selection has its question open and the field has no focus yet, Tab goes to the field,
/// ⌘⇧I changes its kind and Esc closes it.
pub fn on_key(s: &mut Window, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.focused().is_some() || s.composer.as_ref().is_none_or(|c| c.mark.is_none()) {
        return false;
    }
    if ev.key == Key::Tab {
        s.in_ask = true;
        tx.focus("ask-field", true);
        return true;
    }
    if s.field_shortcut(None, ev) {
        return true;
    }
    if ev.key == Key::Escape && s.may_close(s.asking()) {
        s.close_ask();
        return true;
    }
    false
}

/// The composer at the selection, over the text: under it from its left edge, and where the
/// window has no room there, above it or moved left, so that all of it shows.
pub fn floating(s: &Window, look: Look) -> Option<El> {
    let c = s.composer.as_ref()?;
    // A selection made by a key has no box before the next frame.
    let at = c.rect.or_else(|| c.mark.as_ref().and(s.last_rect.get()))?;
    Some(
        card(s, c, look)
            .key("ask-pop")
            .on_hover_change(|s: &mut Window, over, _| s.in_ask = over)
            .anchored_rect(at, Side::Bottom, Align::Start, 6.0),
    )
}

/// The composer: the quote, the field (⌘Enter sends, Esc closes), Send and Cancel; for a host
/// that keeps unfinished input also what the place said, when it says something else now, and
/// the button that drops the words.
pub fn card(s: &Window, c: &Composer, look: Look) -> El {
    let k = look.k;
    let quote = if c.anchor.is_whole_block() {
        look.tr("whole_block")
    } else {
        format!("«{}»", c.anchor.quote)
    };
    let mut card = col()
        .w(340.0)
        .gap(8.0)
        .padding(12.0)
        .radius(10.0)
        .fill(k.c.surface_raised_base)
        .border(1.0, k.c.border_weak)
        .child(
            text(quote)
                .font(look.page.text.note)
                .color(k.c.text_muted)
                .wrap()
                .max_lines(3),
        );
    if let Some(rec) = s.kept.ask.as_ref().filter(|r| s.moved_on(r)) {
        card = card.child(unfinished::was(rec, "ask-was", look));
    }
    let mut buttons = row()
        .w_full()
        .gap(look.page.space.inline)
        .items_center()
        .child(
            main_button(look.tr("send"), look)
                .on_press(|s: &mut Window| s.send_ask())
                .build(k)
                .key("ask-send"),
        )
        .child(
            Button::new(look.tr(s.close_word()))
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut Window| s.close_ask())
                .build(k)
                .key("ask-cancel"),
        );
    if let Some(rec) = s.kept.typed(&s.kept.ask) {
        buttons = buttons.child(unfinished::drop_button(&rec.place, "ask-drop".into(), look));
    }
    card.child(
        field(&c.edit, look.page.text.body, look.tr("ask_hint"), look)
            .key("ask-field")
            .w_full()
            .min_h(64.0)
            .label(look.tr("ask_label"))
            .on_edit(|s: &mut Window| s.field(None))
            .on_submit(|s: &mut Window, _| s.send_ask())
            .on_input_key(|s: &mut Window, key, _| {
                if key.key == Key::Enter && key.mods.cmd {
                    s.send_ask();
                    return true;
                }
                if key.key == Key::Escape && s.may_close(s.asking()) {
                    s.close_ask();
                    return true;
                }
                s.field_shortcut(None, key)
            }),
    )
    .children(instructions::field_kind(s, None, look).map(|b| row().w_full().child(b)))
    .child(buttons)
}
