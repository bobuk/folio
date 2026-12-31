//! A question on a selection (SPEC §7, ported from CM.app's `draft/comments.rs`): select words, and
//! their comment opens with «Прокомментировать», the first typed letter or Tab ([`crate::selection`]).
//! The quote stays painted while the question is written; ⌘Enter sends an Ask on the block's source
//! characters, with all the selected words when they are more than one place holds
//! ([`crate::quotation`]). Where the host takes instructions, ⌘⇧I or a button makes it one.

use folio_core::{Anchor, MessageKind, PartRange};
use rune::{Align, Cx, El, ElementInfo, Key, KeyEvent, Side, TextEdit, TextMark, Tx, col, row};
use rune_kit::{Button, ButtonVariant};

use crate::look::{Look, field, main_button};
use crate::motion::Effect;
use crate::say::text;
use crate::win::Window;
use crate::{instructions, selection, unfinished};

/// How the field of a question comes: down to its place.
pub(crate) const COME: [f32; 2] = [0.0, -6.0];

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
    let height = cx.window_size().1;
    let in_sight = |r: &[f32; 4]| r[1] + r[3] > 0.0 && r[1] < height;
    s.selection_in_sight.set(cx.selection_rects().iter().any(in_sight));
    if let Some(r) = cx.selection_rects().last().copied() {
        s.last_rect.set(Some(r));
    } else if let Some(mark) = s.composer.as_ref().and_then(|c| c.mark.clone()) {
        cx.mark_texts([mark]);
    }
}

/// Closes a question a selection opened and nobody typed in.
pub fn close_untouched(s: &mut Window) {
    if s.composer.as_ref().is_some_and(|c| c.mark.is_some()) && !s.asking() {
        s.close_ask();
    }
}

/// The whole of the text drawn at `path`.
pub(crate) fn drawn_at<'a>(els: &'a [ElementInfo], path: &str) -> Option<&'a str> {
    els.iter().find(|e| e.path == path).and_then(|e| e.text.as_deref())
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

/// Words are selected: see [`selection::on_key`]. While their question is open and the field has no focus yet, Tab goes to the field,
/// ⌘⇧I changes its kind and Esc closes it.
pub fn on_key(s: &mut Window, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape && tx.focused().is_none() && s.stop_moving() {
        return true;
    }
    if selection::on_key(s, ev, tx) {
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
    let card = card(s, c, look)
        .key("ask-pop")
        .on_hover_change(|s: &mut Window, over, _| s.in_ask = over)
        .anchored_rect(at, Side::Bottom, Align::Start, 6.0);
    let key = format!("ask-{}", c.block);
    Some(s.motion.come(Effect::Reveal, &key, card, COME))
}

/// The composer: the quote, the field (⌘Enter sends, Esc closes), Send and Cancel; for a host
/// that keeps unfinished input also what the place said, when it says something else now, and
/// the button that drops the words.
pub fn card(s: &Window, c: &Composer, look: Look) -> El {
    let k = look.k;
    let quote = match &s.about {
        Some(more) => selection::quoted(s, more, "ask-quote".into(), look),
        None => {
            let quote = if c.anchor.is_whole_block() {
                look.tr("whole_block")
            } else {
                format!("«{}»", c.anchor.quote)
            };
            let quote = text(quote).font(look.page.text.note).color(k.c.text_muted);
            quote.wrap().max_lines(3)
        }
    };
    let mut card = col()
        .w(340.0)
        .gap(8.0)
        .padding(12.0)
        .radius(10.0)
        .fill(k.c.surface_raised_base)
        .border(1.0, k.c.border_weak)
        .child(quote);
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
