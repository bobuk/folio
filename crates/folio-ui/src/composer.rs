//! A question on a selection (SPEC §7, ported from CM.app's `draft/comments.rs`): select words
//! of a block and a small composer opens at the selection with the quote. The selection stays, so
//! ⌘C copies it; the field takes the keyboard on a click or Tab. The quote stays painted while the
//! question is written; ⌘Enter sends an Ask on the block's source characters
//! ([`crate::anchor`]). A selection over several blocks only copies: a question is about one. Where
//! the host takes instructions, ⌘⇧I or a button makes it one.

use folio_core::{Anchor, Document, MessageKind, PartRange};
use rune::{
    Align, Cx, El, ElementInfo, Key, KeyEvent, SelectionChange, Side, TextEdit, TextMark, TextSelection, Tx, col, row,
    text,
};
use rune_kit::{Button, ButtonVariant};

use crate::blocks::WORDS;
use crate::look::{Look, field, main_button};
use crate::picked::{InText, Picked, in_parts, in_text, picked};
use crate::texts;
use crate::unfinished::{self, Place};
use crate::win::Window;
use crate::{instructions, reattach};

/// A question being written: on some words of a block, or on the whole block.
pub struct Composer {
    pub block: String,
    /// The words when it was opened; a reload finds them again in the new text.
    pub anchor: Anchor,
    /// The selected text as drawn, painted while the question is written.
    pub mark: Option<TextMark>,
    /// The selection's box; the composer stands under it. `None` with no `mark`: under the block.
    pub rect: Option<[f32; 4]>,
    pub edit: TextEdit,
    /// The words when they are in one part of a decision, as they were picked: the host checks
    /// them against its document when the question comes.
    pub words: Option<PartRange>,
    /// Why the question was not taken; the typed words stay, and words selected anew take the
    /// place of these.
    pub refused: Option<String>,
    /// A question, unless the person said it is an instruction.
    pub kind: MessageKind,
}

impl Composer {
    /// It stands under its block, not at a selection.
    pub fn under_block(&self) -> bool {
        self.rect.is_none() && self.mark.is_none()
    }
}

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
pub fn take_selection(s: &mut Window, c: &SelectionChange, tx: &mut Tx) {
    if let Some(sel) = c.selection() {
        s.forget_pick(sel);
    }
    if c.dragging() {
        return;
    }
    s.hint = None;
    if s.beside.moving.is_some() {
        return c.selection().into_iter().for_each(|sel| reattach::take(sel, tx));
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
    if s.holds_words() {
        return;
    }
    let d = &s.snap.document;
    if s.decision_parts() && in_parts(sel) {
        let sel = sel.clone();
        // The whole of the drawn texts says where in them the words are.
        tx.read_elements(move |s: &mut Window, els, _| take_part(s, &sel, els));
        return;
    }
    if s.beside.between() || s.media.on {
        // The paragraphs stand apart between the cards: each one says where it is in the block. In
        // code one line stands many times: the whole of the drawn text says which one it is.
        let sel = sel.clone();
        tx.read_elements(move |s: &mut Window, els, _| take_text(s, &sel, els));
        return;
    }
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
    s.ask_at(Place::Ask(anchor), Some(first.mark()), s.last_rect.get());
}

/// The whole of the text drawn at `path`.
pub(crate) fn drawn_at<'a>(els: &'a [ElementInfo], path: &str) -> Option<&'a str> {
    els.iter().find(|e| e.path == path).and_then(|e| e.text.as_deref())
}

/// A selection in the words of a block that may be drawn in pieces.
fn take_text(s: &mut Window, sel: &TextSelection, els: &[ElementInfo]) {
    let (block, range) = match in_text(sel, &s.snap.document, |path| drawn_at(els, path)) {
        InText::Nothing => return,
        InText::Blocks => return close_untouched(s),
        InText::Words { block, range } => (block, range),
    };
    if s.editor.as_ref().is_some_and(|e| e.block == block) {
        return;
    }
    let Some(full) = s.snap.document.block(&block).map(|b| b.text()) else {
        return;
    };
    let anchor = range
        .and_then(|r| Anchor::capture(&block, &full, r.start, r.end))
        .unwrap_or_else(|| Anchor::whole(&block));
    let mark = sel.texts().iter().find(|t| t.is_selected()).map(|t| t.mark());
    s.ask_at(Place::Ask(anchor), mark, s.last_rect.get());
}

/// A selection with words of a decision's parts: a question when they are of one part, else what
/// to do instead.
fn take_part(s: &mut Window, sel: &TextSelection, els: &[ElementInfo]) {
    let key = match picked(sel, &s.snap.document, |path| drawn_at(els, path)) {
        Picked::NoPart => return,
        Picked::Blocks => return close_untouched(s),
        Picked::Across => "one_part",
        Picked::Unclear => "part_unclear",
        Picked::Words { block, words } => return ask_words(s, block, words, sel),
    };
    let why = texts::t(s.lang(), key).to_owned();
    close_untouched(s);
    match &mut s.composer {
        // A refused question waits for other words: it says why these are none.
        Some(c) => c.refused = Some(why),
        None => s.hint = Some((why, s.last_rect.get())),
    }
}

/// Opens the composer on words of one part of a decision.
fn ask_words(s: &mut Window, block: String, words: PartRange, sel: &TextSelection) {
    // The word a double click selects, when the field of the own answer is open.
    if s.editor.as_ref().is_some_and(|e| e.block == block) {
        return;
    }
    let mark = sel.texts().iter().find(|t| t.is_selected()).map(|t| t.mark());
    s.ask_at(Place::AskPart { block, words }, mark, s.last_rect.get());
}

/// Why the last selection made no question, where the composer would be.
fn hint(s: &Window, look: Look) -> Option<El> {
    let (words, rect) = s.hint.as_ref()?;
    let k = look.k;
    let card = col()
        .key("part-hint")
        .max_w(340.0)
        .padding(12.0)
        .radius(10.0)
        .fill(k.c.surface_raised_base)
        .border(1.0, look.holds)
        .child(
            text(words)
                .font(look.page.text.small)
                .color(k.c.text_strong)
                .wrap()
                .key("part-hint-words"),
        );
    Some(card.anchored_rect((*rect)?, Side::Bottom, Align::Start, 6.0))
}

/// While a selection has its question open and the field has no focus yet, Tab goes to the field,
/// ⌘⇧I changes its kind and Esc closes it.
pub fn on_key(s: &mut Window, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape && tx.focused().is_none() && s.stop_moving() {
        return true;
    }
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
    let Some(c) = s.composer.as_ref() else {
        return hint(s, look);
    };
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
    if let Some(why) = &c.refused {
        card = card.child(
            text(why)
                .font(look.page.text.note)
                .color(look.holds)
                .wrap()
                .key("ask-refused"),
        );
    }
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
