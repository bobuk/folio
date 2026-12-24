//! One block: its heading, its words as Markdown (or a decision's option rows), the host's
//! part under it, the threads on it, and a mark on the margin when it changed or an answer came
//! since the person looked. A press on a marked block marks it looked at
//! (where the host follows the changes, the mark opens what changed, [`crate::changes`]); a double click on a
//! text block's words opens its editor ([`crate::edit`]).

use folio_core::{Author, Block, Content, Resolution, byte_range};
use rune::{Color, El, Tx, col, el, row, text};
use rune_kit::markdown::Highlight;
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, ControlSize, Markdown, MarkdownStyle};

use crate::edit::{self, Writes};
use crate::look::Look;
use crate::navigation::place;
use crate::search::{self, Field};
use crate::win::Window;
use crate::{agent, changes, composer, decision, pick, threads, unfinished};

/// The key of a block's words; a selection's path starts with it.
pub const WORDS: &str = "md-";

pub fn block(s: &Window, b: &Block, look: Look) -> El {
    let k = look.k;
    let space = &look.page.space;
    let d = &s.snap.document;
    let mine: Vec<_> = d.threads.iter().filter(|t| t.block() == b.id).collect();
    let fresh = mine.iter().any(|t| s.fresh(t));
    let mut top = row().w_full().gap(space.inline).items_center();
    let mut titled = false;
    let by_you = (b.author == Author::Person).then_some("by_you");
    for key in agent::rewrite_key(s, b).into_iter().chain(by_you) {
        titled = true;
        top = top.child(Badge::new(look.tr(key)).variant(BadgeVariant::Subtle).build(k));
    }
    top = top.child(match &b.heading {
        Some(h) => {
            titled = true;
            let mut h = text(h)
                .font(look.page.text.block)
                .color(k.c.text_strong)
                .wrap()
                .grow(1.0)
                .min_w(0.0);
            if s.changes.on {
                h = h.key(format!("heading-{}", b.id));
            }
            search::paint(s, h, &Field::Heading(b.id.clone()), k)
        }
        None => el().grow(1.0),
    });
    let id = b.id.clone();
    let ask = Button::new(look.tr("ask"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut Window, tx: &mut Tx| s.ask_block(&id, tx))
        .build(k)
        .key(format!("ask-{}", b.id));
    let content = match &b.content {
        Content::Text { text } => match s.editor_on(&b.id, Writes::Text) {
            Some(e) => edit::editor(s, e, Some(text.clone()), look),
            None => editable(words(s, b, text, k.c.text_base, look), &b.id, look),
        },
        Content::Decision(dec) if s.decision_parts() => decision::decision(s, b, dec, look),
        Content::Decision(dec) => pick::decision(s, b, dec, look),
    };
    // A block with no heading starts with its words, as in CM's Draft; «Спросить» stands
    // beside them.
    let head = if titled {
        col().w_full().gap(space.block).child(top.child(ask)).child(content)
    } else {
        row()
            .w_full()
            .gap(space.apart)
            .items_start()
            .child(col().grow(1.0).min_w(0.0).child(content))
            .child(ask)
    };
    // Keyed, so a press on the words keeps its path when the mark above it goes: the first
    // click of a double click marks the block looked at, the second still opens the editor.
    let head = head.key(format!("top-{}", b.id));
    // A changed block, or one with a new answer, has an accent edge on its left (CM decision
    // 45); the rest keep the same room.
    let changed = if s.changes.on { false } else { !b.seen };
    let why = mark(changed, fresh, look);
    let edge = match changes::edge(s, &b.id, look) {
        Some(color) => color,
        None if why.is_some() => look.accent,
        None => Color::TRANSPARENT,
    };
    let sign = changes::mark(s, &b.id, look);
    let mut c = col()
        .key(format!("block-{}", b.id))
        .w_full()
        .gap(space.block)
        .pl(space.block_inset)
        .border_sides([0.0, 0.0, 0.0, space.mark], edge);
    if let Some(why) = &why {
        c = c.help(why.clone());
        if sign.is_none() {
            c = c.child(el().size(0.0, 0.0).key(format!("mark-{}", b.id)));
        }
    }
    c = c.children(sign).child(head).children(changes::panel(s, &b.id, look));
    if let Some(p) = s.parts().under_block(s, b, look) {
        c = c.child(p);
    }
    c = c.children(unfinished::on_block(s, b, look));
    for t in mine {
        c = c.child(threads::thread(s, t, look));
    }
    if let Some(cm) = s.composer.as_ref().filter(|c| c.block == b.id && c.under_block()) {
        c = c.child(composer::card(s, cm, look).key("ask-inline"));
    }
    if why.is_some() {
        let id = b.id.clone();
        c = c.on_press(move |s: &mut Window| s.look_block(&id));
    }
    place(s, c, look)
}

/// What is new on a block: it changed, an answer came, or both.
fn mark(changed: bool, fresh: bool, look: Look) -> Option<String> {
    match (changed, fresh) {
        (true, true) => Some(format!("{} · {}", look.tr("changed"), look.tr("new_answer"))),
        (true, false) => Some(look.tr("changed")),
        (false, true) => Some(look.tr("new_answer")),
        (false, false) => None,
    }
}

/// The words of a block as Markdown: selectable, keyed by the block id so a selection names its
/// block. The quotes of its open threads are painted lightly, the quote of a question being
/// written on it strongly.
pub fn words(s: &Window, b: &Block, t: &str, color: Color, look: Look) -> El {
    let k = look.k;
    let style = MarkdownStyle::from_kit(k).body_font(look.page.text.body).text(color);
    let at = |a: &folio_core::Anchor| match b.resolve(a) {
        Resolution::Resolved { start, end } => Some(byte_range(t, start..end)),
        _ => None,
    };
    let quiet = Highlight::new().bg(look.accent.alpha(0.12)).radius(3.0);
    let mut marks = s.changed_words(&b.id, None);
    let threads = s.snap.document.threads.iter();
    let open = threads.filter(|th| th.block() == b.id && !th.closed());
    marks.extend(open.filter_map(|th| at(&th.anchor)).map(|r| (vec![r], quiet.clone())));
    if let Some(r) = s
        .composer
        .as_ref()
        .filter(|c| c.block == b.id)
        .and_then(|c| at(&c.anchor))
    {
        marks.push((vec![r], Highlight::new().bg(look.accent.alpha(0.3)).radius(3.0)));
    }
    marks.extend(search::marks(s, &Field::Body(b.id.clone())));
    let md = Markdown::new(t.to_owned())
        .selectable(true)
        .style(style)
        .highlights(marks);
    crate::links::wire(md, look.accent)
        .build(k)
        .key(format!("{WORDS}{}", b.id))
        .w_full()
        // Markdown makes a group of its own; without it a selection goes on over the blocks of the
        // page, whose group is the document's.
        .selection_group(false)
}

/// A text block's words: a double click opens its editor (CM's Draft has no «Edit» button).
fn editable(words: El, id: &str, look: Look) -> El {
    let id = id.to_owned();
    words
        .help(look.tr("edit_help"))
        .on_double_press(move |s: &mut Window, tx: &mut Tx| {
            s.open_editor(&id, Writes::Text, tx);
        })
}
