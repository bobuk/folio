//! One block: its heading, its words as Markdown (or a decision's option rows), the threads on
//! it, and a mark on the margin when it changed or an answer came since the person looked. A
//! press on a marked block marks it looked at.

use folio_core::{Author, Block, Content, Resolution, byte_range};
use rune::{Color, El, Tx, col, el, row, text};
use rune_kit::markdown::Highlight;
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, ControlSize, Markdown, MarkdownStyle};

use crate::look::Look;
use crate::win::Window;
use crate::{composer, pick, threads};

/// The key of a block's words; a selection's path starts with it.
pub const WORDS: &str = "md-";

pub fn block(s: &Window, b: &Block, look: Look) -> El {
    let k = look.k;
    let d = &s.snap.document;
    let mine: Vec<_> = d.threads.iter().filter(|t| t.block() == b.id).collect();
    let fresh = mine.iter().any(|t| s.fresh(t));
    let mut top = row().w_full().gap(8.0).items_center();
    for (on, key) in [(b.rewrite, "rewrite"), (b.author == Author::Person, "by_you")] {
        if on {
            top = top.child(Badge::new(look.tr(key)).variant(BadgeVariant::Subtle).build(k));
        }
    }
    top = top.child(match &b.heading {
        Some(h) => text(h)
            .font(k.ty.body_medium)
            .color(k.c.text_strong)
            .wrap()
            .grow(1.0)
            .min_w(0.0),
        None => el().grow(1.0),
    });
    let id = b.id.clone();
    top = top.child(
        Button::new(look.tr("ask"))
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut Window, tx: &mut Tx| s.ask_block(&id, tx))
            .build(k)
            .key(format!("ask-{}", b.id)),
    );
    let mut body = col().w_full().min_w(0.0).gap(8.0).grow(1.0).child(top);
    body = body.child(match &b.content {
        Content::Text { text } => words(s, b, text, k.c.text_base, look),
        Content::Decision(dec) => pick::decision(s, b, dec, look),
    });
    for t in mine {
        body = body.child(threads::thread(s, t, look));
    }
    if let Some(c) = s.composer.as_ref().filter(|c| c.block == b.id && c.rect.is_none()) {
        body = body.child(composer::card(c, look).key("ask-inline"));
    }
    let marked = !b.seen || fresh;
    let c = row()
        .key(format!("block-{}", b.id))
        .w_full()
        .gap(10.0)
        .items_stretch()
        .child(margin(b, fresh, look))
        .child(body);
    if marked {
        let id = b.id.clone();
        c.on_press(move |s: &mut Window| s.look_block(&id))
    } else {
        c
    }
}

/// The mark on the margin: a bar in the accent colour, named by what is new.
fn margin(b: &Block, fresh: bool, look: Look) -> El {
    let why = match (!b.seen, fresh) {
        (true, true) => Some(format!("{} · {}", look.tr("changed"), look.tr("new_answer"))),
        (true, false) => Some(look.tr("changed")),
        (false, true) => Some(look.tr("new_answer")),
        (false, false) => None,
    };
    match why {
        Some(why) => el()
            .key(format!("mark-{}", b.id))
            .w(3.0)
            .radius(2.0)
            .fill(look.accent)
            .help(why),
        None => el().w(3.0),
    }
}

/// The words of a block as Markdown: selectable, keyed by the block id so a selection names its
/// block. The quotes of its open threads are painted lightly, the quote of a question being
/// written on it strongly.
pub fn words(s: &Window, b: &Block, t: &str, color: Color, look: Look) -> El {
    let k = look.k;
    let style = MarkdownStyle::from_kit(k).body_font(k.ty.body).text(color);
    let at = |a: &folio_core::Anchor| match a.resolve(t) {
        Resolution::Resolved { start, end } => Some(byte_range(t, start..end)),
        _ => None,
    };
    let quiet = Highlight::new().bg(look.accent.alpha(0.12)).radius(3.0);
    let mut marks: Vec<_> = s
        .snap
        .document
        .threads
        .iter()
        .filter(|th| th.block() == b.id && !th.closed())
        .filter_map(|th| at(&th.anchor))
        .map(|r| (r, quiet.clone()))
        .collect();
    if let Some(r) = s
        .composer
        .as_ref()
        .filter(|c| c.block == b.id)
        .and_then(|c| at(&c.anchor))
    {
        marks.push((r, Highlight::new().bg(look.accent.alpha(0.3)).radius(3.0)));
    }
    Markdown::new(t.to_owned())
        .selectable(true)
        .style(style)
        .highlights(marks)
        .build(k)
        .key(format!("{WORDS}{}", b.id))
        .w_full()
}
