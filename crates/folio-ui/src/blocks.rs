//! One block: its heading, its words as Markdown (or a decision's option rows), the host's
//! part under it, the threads on it, and a mark on the margin when it changed or an answer came
//! since the person looked. A press on a marked block marks it looked at
//! (where the host follows the changes, the mark opens what changed, [`crate::changes`]); a double click on a
//! text block's words opens its editor ([`crate::edit`]).

use std::ops::Range;

use folio_core::{Author, Block, Content, Resolution, Thread, byte_range};
use rune::{Color, El, Transition, Tx, col, el, row};
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, ControlSize, MarkdownStyle};

use crate::edit::{self, Writes};
use crate::look::Look;
use crate::media::{self, Spot, Words};
use crate::motion::{Effect, see};
use crate::navigation::place;
use crate::pieces::Piece;
use crate::say::{markdown, text};
use crate::search::{self, Field};
use crate::signs::Sign;
use crate::win::Window;
use crate::{
    agent, beside, changes, composer, decision, footer, history, ordinary, pick, pieces, selection, threads, unfinished,
};

/// The key of a block's words; a selection's path starts with it.
pub const WORDS: &str = "md-";

/// How much of their colour the old words of a block lose while the agent writes new ones.
const PALE: f32 = 0.58;

pub fn block(s: &Window, b: &Block, look: Look) -> El {
    let k = look.k;
    let space = &look.page.space;
    let d = &s.snap.document;
    let mine: Vec<_> = d.threads.iter().filter(|t| t.block() == b.id).collect();
    let fresh = mine.iter().any(|t| s.fresh(t));
    let mut top = row().w_full().gap(space.inline).items_center();
    let mut titled = false;
    let by_you = (b.author == Author::Person).then_some("by_you");
    let writes = agent::writes(s).contains(&b.id);
    let pen = format!("pen-{}", b.id);
    top = top.children(writes.then(|| s.motion.pen(&pen, look)));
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
    let ask = match history::button(s, &b.id, look) {
        Some(versions) => row().items_center().child(versions).child(ask),
        None => ask,
    };
    let content = match &b.content {
        Content::Text { text } => match s.editor_on(&b.id, Writes::Text) {
            Some(e) => edit::editor(s, e, Some(text.clone()), look),
            None => {
                let color = k.c.text_base;
                let left = if s.beside.on { pale(s, &b.id) } else { 1.0 };
                words(s, b, text, color.alpha(color.a * left), look)
            }
        },
        Content::Decision(dec) if s.decision_parts() => decision::decision(s, b, dec, look),
        Content::Decision(dec) => pick::decision(s, b, dec, look),
    };
    let content = body(s, &b.id, content);
    // A block with no heading starts with its words, as in CM's Draft; «Спросить» stands
    // beside them.
    let head = if titled {
        col().w_full().gap(space.block).child(top.child(ask)).child(content)
    } else {
        row()
            .w_full()
            .gap(space.apart)
            .items_start()
            .child(content.grow(1.0).min_w(0.0))
            .child(ask)
    };
    // Keyed, so a press on the words keeps its path when the mark above it goes: the first
    // click of a double click marks the block looked at, the second still opens the editor.
    let key = format!("top-{}", b.id);
    let r = &s.snap.readiness;
    let holds = r.waiting.contains(&b.id) || r.rewriting.contains(&b.id);
    let going = s.motion.at(Effect::Dot, &b.id);
    let dot = (holds && !d.done() || going.is_some()).then(|| {
        let line = look.page.text.block.line_px();
        let dot = match going.filter(|_| !holds) {
            Some(part) => footer::dot(false, look).opacity(1.0 - part).scale(1.0 - 0.8 * part),
            None => footer::dot(!r.waiting.contains(&b.id), look),
        };
        dot.transition(Transition::none())
            .absolute(-footer::DOT - 6.0, (line - footer::DOT) / 2.0)
            .key(format!("dot-{}", b.id))
    });
    let head = selection::steady(s, head.key(key.clone()).children(dot), &key);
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
    let lit = s.motion.light(Effect::Flash, &b.id, look.accent);
    let lit = lit.or_else(|| s.motion.light(Effect::Arrive, &format!("block-{}", b.id), look.accent));
    if let Some(color) = lit {
        c = c.fill(color);
    }
    if writes {
        let there = s.motion.paleness(&b.id, true);
        let (name, high) = (format!("stripe-{}", b.id), s.motion.seen.block(&b.id));
        c = c.child(s.motion.stripe(&pen, name, high, there, look));
    }
    if let Some(why) = &why {
        c = c.help(why.clone());
        if sign.is_none() {
            c = c.child(el().size(0.0, 0.0).key(format!("mark-{}", b.id)));
        }
    }
    c = c.children(sign).child(head).children(changes::panel(s, &b.id, look));
    c = c.children(history::panel(s, &b.id, look));
    if let Some(p) = s.parts().under_block(s, b, look) {
        c = c.child(p);
    }
    c = c.children(ordinary::offers(s, b, look));
    c = c.children(unfinished::on_block(s, b, look));
    if s.beside.on {
        c = c.children(beside::under(s, b, look));
    } else {
        for t in mine {
            let key = format!("thread-{}", t.id);
            c = c.child(selection::steady(s, threads::thread(s, t, look), &key));
        }
    }
    if let Some(cm) = s.composer.as_ref().filter(|c| c.block == b.id && c.under_block()) {
        let card = composer::card(s, cm, look).key("ask-inline");
        let key = format!("ask-{}", b.id);
        c = c.child(s.motion.come(Effect::Reveal, &key, card, composer::COME));
    }
    if why.is_some() {
        let id = b.id.clone();
        c = c.on_press(move |s: &mut Window| s.look_block(&id));
    }
    let c = selection::steady(s, c, &format!("block-{}", b.id));
    place(s, c, look)
}

/// The place of a block's words. While they change it has a height of its own, and the words inside
/// have all of theirs; the old words of a block the agent writes anew are pale.
fn body(s: &Window, id: &str, content: El) -> El {
    let body = col().key(see::body_key(id)).w_full().child(content);
    let body = match s.motion.seen.height(id) {
        Some(h) => body.h(h).clip_y(),
        None => body,
    };
    match pale(s, id) {
        // The cards of the threads stand among the words: only the colour of these is pale.
        _ if s.beside.on => body,
        1.0 => body,
        left => body.opacity(left),
    }
}

/// How much of their colour a block's words have: less while the agent writes new ones.
fn pale(s: &Window, id: &str) -> f32 {
    1.0 - PALE * s.motion.paleness(id, agent::writes(s).contains(id))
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
/// written on it strongly. In a narrow page the cards of its threads stand between its paragraphs.
fn words(s: &Window, b: &Block, t: &str, color: Color, look: Look) -> El {
    let quotes = beside::quotes(s, b, None);
    let mut signs = s.changed_words(&b.id, None);
    let quote = |(th, r): &(&Thread, Range<usize>)| (byte_range(t, r.clone()), Sign::Quote(th.id.clone()));
    signs.extend(quotes.iter().map(quote));
    let written = s.composer.as_ref().filter(|c| c.block == b.id);
    let written = written.and_then(|c| match b.resolve(&c.anchor) {
        Resolution::Resolved { start, end } => Some(start..end),
        _ => None,
    });
    let moved = s.beside.moving.as_ref().and_then(|m| m.in_text(b));
    let written = written.into_iter().chain(moved.map(|r| r.start..r.end));
    signs.extend(written.map(|r| (byte_range(t, r), Sign::Written)));
    let field = Field::Body(b.id.clone());
    let mut marks = search::marks(s, &field);
    let coming = s.motion.coming(&format!("{WORDS}{}", b.id), t, look);
    marks.extend(coming.as_ref().and_then(|c| c.light(look)));
    let hit = s.hit_in(&field);
    let draw = |piece: Option<&Piece>, key: String| {
        let style = MarkdownStyle::from_kit(look.k)
            .body_font(look.page.text.body)
            .text(color);
        let src = piece.map_or(t, |p| &p.src);
        let inside = |r: &Range<usize>| piece.map_or(Some(r.clone()), |p| p.inside(r));
        let words = Words {
            spot: Spot::Block(b.id.clone(), piece.map(|p| p.range.clone())),
            src,
            signs: signs
                .iter()
                .filter_map(|(r, s)| Some((inside(r)?, s.clone())))
                .collect(),
            marks: piece.map_or_else(|| marks.clone(), |p| p.marks(&marks)),
            hit: hit.as_ref().and_then(inside),
            coming: coming.clone(),
            color,
        };
        let md = markdown(src).style(style);
        let md = media::draw(s, md, words, look, |md| {
            crate::links::wire(md, look.accent)
                .build(look.k)
                .key(key.clone())
                .w_full()
                // Markdown makes a group of its own; without it a selection goes on over the blocks
                // of the page, whose group is the document's.
                .selection_group(false)
        });
        let ids = quotes.iter().map(|(t, _)| t.id.clone()).collect();
        editable(s, beside::follow(s, md, &key, ids), &b.id, look)
    };
    let key = format!("{WORDS}{}", b.id);
    let cards = beside::between(s, b);
    if cards.is_empty() {
        return draw(None, key);
    }
    let ends: Vec<usize> = cards.iter().map(|(_, end)| byte_range(t, 0..*end).end).collect();
    let mut c = col().key(key).w_full().gap(look.page.space.block);
    for p in pieces::split(t, &ends) {
        let after = p.after.iter().map(|&i| cards[i].0).collect();
        c = c
            .child(draw(Some(&p), pieces::key(&b.id, &p.range)))
            .children(beside::cards(s, after, look));
    }
    c
}

/// A text block's words: a double click opens its editor (CM's Draft has no «Edit» button).
/// Where the text is not folio's to write, it opens nothing.
fn editable(s: &Window, words: El, id: &str, look: Look) -> El {
    if !s.ordinary.text_edits {
        return words;
    }
    let id = id.to_owned();
    words
        .help(look.tr("edit_help"))
        .on_double_press(move |s: &mut Window, tx: &mut Tx| {
            s.open_editor(&id, Writes::Text, tx);
        })
}
