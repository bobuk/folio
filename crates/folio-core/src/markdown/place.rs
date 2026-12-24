//! Threads of ordinary Markdown when a list became a decision, or is text again: their words
//! are in the file as before, but another block or part has them now. A thread is moved only by
//! its words in its section, as [`crate::lookup`] finds them.

use super::plain::{Piece, Plain};
use super::sections::join;
use crate::model::{Anchor, Block, Content, Part, PartKind, Resolution, Thread};

/// Characters `start..end` of the text of lines `from..`.
struct Spot {
    /// The first and last line.
    lines: (usize, usize),
    start: usize,
    end: usize,
}

/// `t` where its words are among `blocks`; as it is when that is not certain.
pub(crate) fn of(p: &Plain, src: &str, blocks: &[Block], t: &Thread) -> Thread {
    let anchor = anchor(p, src, blocks, &t.anchor);
    Thread {
        anchor: anchor.unwrap_or_else(|| t.anchor.clone()),
        ..t.clone()
    }
}

fn anchor(p: &Plain, src: &str, blocks: &[Block], a: &Anchor) -> Option<Anchor> {
    let here = blocks.iter().find(|b| b.id == a.block);
    let decision = here.is_some_and(|b| b.content.decision().is_some());
    let fits = here.is_some_and(|b| !matches!(b.resolve(a), Resolution::Orphaned));
    if fits && (a.is_whole_block() || a.part.is_some() || !decision) {
        return None;
    }
    let section = section(p, a)?;
    let pieces: Vec<&Piece> = p.pieces.iter().filter(|x| x.section == section).collect();
    if a.is_whole_block() {
        let block = pieces.first()?.block.clone();
        return Some(Anchor { block, ..a.clone() });
    }
    let text = &p.sections[section].text;
    let words = Anchor {
        part: None,
        ..a.clone()
    };
    let Resolution::Resolved { start, end } = words.resolve(text) else {
        return None;
    };
    let from = p.sections[section].body.0;
    let line = |at: usize| from + text.chars().take(at).filter(|c| *c == '\n').count();
    let spot = Spot {
        lines: (line(start), line(end.saturating_sub(1))),
        start,
        end,
    };
    let inside = |x: &&&Piece| x.body.0 <= spot.lines.0 && spot.lines.1 < x.body.1;
    let piece = pieces.iter().find(inside)?;
    let block = blocks.iter().find(|b| b.id == piece.block)?;
    part(p, src, piece, block, section, &spot)
}

/// The section of a block, also of one that is gone.
fn section(p: &Plain, a: &Anchor) -> Option<usize> {
    if let Some(piece) = p.pieces.iter().find(|x| x.block == a.block) {
        return Some(piece.section);
    }
    let gone = p.notes.decisions.iter().find(|d| d.block == a.block);
    let id = gone.map_or(&a.block, |d| &d.section);
    p.sections.iter().position(|s| s.id == *id)
}

/// The words at `spot` in the text of the part that has them all.
fn part(p: &Plain, src: &str, piece: &Piece, block: &Block, section: usize, spot: &Spot) -> Option<Anchor> {
    let whole = &p.sections[section].text;
    let first = p.sections[section].body.0;
    // Characters of the section before line `l`.
    let before = |l: usize| match l > first {
        true => join(src, &p.lines, (first, l)).chars().count() + 1,
        false => 0,
    };
    let quote: String = whole.chars().skip(spot.start).take(spot.end - spot.start).collect();
    let (Content::Decision(d), Some(live)) = (&block.content, &piece.live) else {
        let from = before(piece.body.0);
        return Anchor::capture(&block.id, &block.text(), spot.start - from, spot.end - from);
    };
    let [question, reason] = p.around(src, piece, live.list);
    let holds = |(a, b): (usize, usize)| a <= spot.lines.0 && spot.lines.1 < b;
    for (kind, lines, text) in [
        (PartKind::Question, question, &d.question),
        (PartKind::Reason, reason, &d.reason),
    ] {
        if holds(lines) {
            let from = before(lines.0);
            return Anchor::capture_part(&block.id, Part::of(kind), text, spot.start - from, spot.end - from);
        }
    }
    let list = &p.lists[live.list];
    let i = list.items.iter().position(|i| holds((i.lines.0, i.lines.1 + 1)))?;
    let option = &d.options[i];
    // The option reads without its box, label and indent: the same words are as many before
    // them, counted from where its text starts. Words of the box or the label are not in it.
    let at = list.text_start(src, i);
    let (top, last) = list.items[i].lines;
    let line = (top..=last).rev().find(|&l| p.lines[l].start <= at)?;
    let from = before(line) + src[p.lines[line].start..at].chars().count();
    if spot.start < from {
        // With no part it would be looked for in the answer, among other words. This one is
        // found nowhere, and keeps its words for when the list is text again.
        let nowhere = Some(Part::of(PartKind::Unknown));
        let block = &block.id;
        return Anchor::capture(block, whole, spot.start, spot.end).map(|a| Anchor { part: nowhere, ..a });
    }
    let over: String = whole.chars().skip(from).take(spot.end - from).collect();
    let nth = over.matches(quote.as_str()).count().checked_sub(1)?;
    let (at, _) = option.text.match_indices(quote.as_str()).nth(nth)?;
    let start = option.text[..at].chars().count();
    let of = Part::option(PartKind::OptionText, option.id.clone()?);
    Anchor::capture_part(&block.id, of, &option.text, start, start + quote.chars().count())
}
