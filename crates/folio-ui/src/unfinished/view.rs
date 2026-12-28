//! The parts of the window for unfinished input: a row under the block for each closed field,
//! the input whose place is gone on top of the page with what the place said, the button that
//! drops one, and why the host could not keep it. Nothing here draws for a host that keeps none.

use folio_core::{Block, MessageKind};
use rune::{El, Tx, col, row};
use rune_kit::{Button, ButtonVariant, ControlSize};

use super::{Place, Unfinished};
use crate::look::Look;
use crate::say::text;
use crate::win::Window;

/// What it is, in the person's words: «Вопрос к «…»», «Правка», …
fn what(s: &Window, i: &Unfinished, look: Look) -> String {
    let order = i.kind == MessageKind::Instruction;
    let key = |question, instruction| if order { instruction } else { question };
    match &i.place {
        Place::Ask(_) | Place::AskPart { .. } if s.kept.selected(&i.place).is_some() => {
            let words = s.kept.selected(&i.place).map(|w| w.text.replace('\n', " "));
            look.tf(key("kept_ask", "kept_order"), &[("quote", &words.unwrap_or_default())])
        }
        Place::Ask(a) if a.is_whole_block() => look.tr(key("kept_ask_block", "kept_order_block")),
        Place::Ask(a) => look.tf(key("kept_ask", "kept_order"), &[("quote", &a.quote)]),
        Place::AskPart { block, words } => {
            let quote = words.picked(block).map(|a| a.quote).unwrap_or_default();
            look.tf(key("kept_ask", "kept_order"), &[("quote", &quote)])
        }
        Place::Reply(_) => look.tr(key("kept_reply", "kept_reply_order")),
        Place::Own(_) => look.tr("kept_own"),
        Place::Edit(_) => look.tr("kept_edit"),
    }
}

/// «Удалить набранное»: drops the input of one place.
pub fn drop_button(place: &Place, key: String, look: Look) -> El {
    let place = place.clone();
    Button::new(look.tr("drop_typed"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut Window| s.drop_typed(&place))
        .build(look.k)
        .key(key)
}

/// The input typed, or that all of it was taken out.
fn typed(i: &Unfinished, look: Look) -> String {
    if i.text.trim().is_empty() {
        look.tr("kept_empty")
    } else {
        i.text.clone()
    }
}

/// The closed fields of block `b`, each with a button that opens it again.
pub fn on_block(s: &Window, b: &Block, look: Look) -> Vec<El> {
    let k = look.k;
    let (ty, space) = (&look.page.text, &look.page.space);
    let open = |p: &Place| {
        [&s.kept.ask, &s.kept.field]
            .into_iter()
            .flatten()
            .any(|r| r.place == *p)
    };
    let mine = |i: &&Unfinished| match &i.place {
        Place::Ask(a) => a.block == b.id,
        Place::Own(id) | Place::Edit(id) | Place::AskPart { block: id, .. } => *id == b.id,
        Place::Reply(_) => false,
    };
    let closed = s.kept.items.iter().filter(mine);
    let closed = closed.filter(|i| !open(&i.place) && s.has_place(&i.place));
    let one = |(n, i): (usize, &Unfinished)| {
        let place = i.place.clone();
        let words = format!("{}: {}", what(s, i, look), typed(i, look).replace('\n', " "));
        row()
            .key(format!("kept-{}-{n}", b.id))
            .selection_group(true)
            .w_full()
            .gap(space.inline)
            .items_center()
            .child(
                text(words)
                    .font(ty.note)
                    .color(k.c.text_muted)
                    .truncate()
                    .shrink()
                    .min_w(0.0),
            )
            .child(
                Button::new(look.tr("kept_open"))
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Small)
                    .on_press(move |s: &mut Window, tx: &mut Tx| s.resume(&place, tx))
                    .build(k)
                    .key(format!("kept-open-{}-{n}", b.id)),
            )
            .child(drop_button(&i.place, format!("kept-drop-{}-{n}", b.id), look))
    };
    closed.enumerate().map(one).collect()
}

/// What the place said when the field opened, with the own answer a decision had then.
pub fn was(rec: &Unfinished, key: &str, look: Look) -> El {
    let (ty, space) = (&look.page.text, &look.page.space);
    let said = match &rec.place {
        Place::Own(_) if !rec.start.is_empty() => {
            format!("{}\n\n{}: {}", rec.source, look.tr("own_label"), rec.start)
        }
        _ => rec.source.clone(),
    };
    col()
        .key(key.to_owned())
        .w_full()
        .gap(space.tight)
        .child(
            text(look.tr("kept_was"))
                .font(ty.note_strong)
                .color(look.k.c.text_muted)
                .wrap(),
        )
        .child(
            text(said)
                .font(ty.note)
                .color(look.k.c.text_muted)
                .wrap()
                .selectable(true),
        )
}

/// The input whose place is gone: its words and what the place said, to read and to copy.
pub fn lost(s: &Window, look: Look) -> Option<El> {
    let k = look.k;
    let (ty, space) = (&look.page.text, &look.page.space);
    let gone: Vec<_> = s.kept.items.iter().filter(|i| !s.has_place(&i.place)).collect();
    if gone.is_empty() {
        return None;
    }
    let mut all = look
        .page
        .suggestion
        .on(col().key("lost").w_full().gap(space.block))
        .child(text(look.tr("lost")).font(ty.small_strong).color(look.holds).wrap());
    for (n, i) in gone.into_iter().enumerate() {
        let words = i.text.clone();
        let copy = Button::new(look.tr("copy_typed"))
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .on_press(move |_: &mut Window, tx: &mut Tx| tx.copy(words.clone()))
            .build(k)
            .key(format!("lost-copy-{n}"));
        all = all.child(
            col()
                .key(format!("lost-{n}"))
                .w_full()
                .gap(space.lines)
                .child(
                    text(format!("{} · {}", i.name, what(s, i, look)))
                        .font(ty.note_strong)
                        .color(k.c.text_strong)
                        .wrap(),
                )
                .child(
                    text(typed(i, look))
                        .font(ty.small)
                        .color(k.c.text_base)
                        .wrap()
                        .selectable(true)
                        .key(format!("lost-text-{n}")),
                )
                .child(was(i, &format!("lost-was-{n}"), look))
                .child(row().gap(space.inline).child(copy).child(drop_button(
                    &i.place,
                    format!("lost-drop-{n}"),
                    look,
                ))),
        );
    }
    Some(all)
}

/// Why the host could not keep or read the input: it stays only while the window is open.
pub fn error(s: &Window, look: Look) -> Option<El> {
    let why = s.kept.error.as_ref()?;
    let words = look.tf("kept_error", &[("what", why)]);
    Some(
        text(words)
            .font(look.page.text.note)
            .color(look.holds)
            .wrap()
            .key("kept-error"),
    )
}
