//! Comparing words with words: the context of an anchor, and the quote with a text that reads
//! almost like it.

use std::ops::Range;

use super::shown::{Kind, Token};

/// Words of the text around a place that are compared beyond the length of the context: small
/// words put in there do not push the rest out.
pub(super) const SLACK: usize = 4;

/// A side of the context with fewer letters stands in many places and says nothing of one.
pub(super) const WORDS_TELL: usize = 8;

/// One side of the context against the text at that side of a place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Side {
    /// Letters that agree, of all; paragraph edges and signs count a little.
    pub agrees: usize,
    pub of: usize,
    /// Letters of words alone.
    pub words: usize,
    pub words_of: usize,
}

impl Side {
    pub fn percent(self) -> usize {
        (self.agrees * 100).checked_div(self.of).unwrap_or(0)
    }

    /// It has no words, or enough of it agrees.
    pub fn holds(self, least: usize) -> bool {
        self.words_of == 0 || self.percent() >= least
    }
}

/// One side of the context, from the quote outwards, against the text there: the most letters
/// that agree in the same order, less the letters of the text that had to be passed over to
/// reach them. `cut`: the farthest word may be cut by the limit.
pub(super) fn side(context: &[&Token], text: &[Token], cut: bool, tail: bool) -> Side {
    let text = &text[..text.len().min(context.len() + SLACK)];
    let agrees = |i: usize, t: &Token| {
        let c = context[i];
        if cut && i + 1 == context.len() && c.cut_of(t, tail) {
            c.weight
        } else {
            c.agrees(t)
        }
    };
    // (all less what was passed over, words) of the best way through context[..i] that used
    // text[..j]; words of the context that are not there cost nothing more.
    type Way = (isize, usize);
    let passed = |way: Way, t: &Token| (way.0 - t.weight as isize, way.1);
    let mut row: Vec<Way> = vec![(0, 0)];
    for t in text {
        row.push(passed(row[row.len() - 1], t));
    }
    let mut best: Way = (0, 0);
    for (i, c) in context.iter().enumerate() {
        let mut diagonal = row[0];
        for (j, t) in text.iter().enumerate() {
            let above = row[j + 1];
            let n = agrees(i, t);
            let mut way = above.max(passed(row[j], t));
            if n > 0 {
                let word = if c.kind == Kind::Word { n } else { 0 };
                way = way.max((diagonal.0 + n as isize, diagonal.1 + word));
            }
            row[j + 1] = way;
            best = best.max(way);
            diagonal = above;
        }
    }
    Side {
        agrees: best.0.max(0) as usize,
        words: best.1,
        of: context.iter().map(|t| t.weight).sum(),
        words_of: context.iter().filter(|t| t.kind == Kind::Word).map(|t| t.weight).sum(),
    }
}

/// How much `quote` and `text` agree: twice the letters that agree in the same order, of the
/// letters of both, in percent.
pub(super) fn agreement(quote: &[Token], text: &[Token]) -> usize {
    let all: usize = quote.iter().chain(text).map(|t| t.weight).sum();
    let mut row = vec![0usize; text.len() + 1];
    for q in quote {
        let mut diagonal = 0;
        for (j, t) in text.iter().enumerate() {
            let above = row[j + 1];
            let n = q.agrees(t);
            let with = if n > 0 { diagonal + n } else { 0 };
            row[j + 1] = with.max(above).max(row[j]);
            diagonal = above;
        }
    }
    (200 * row.last().copied().unwrap_or(0)).checked_div(all).unwrap_or(0)
}

/// A stretch of a text that reads like the quote.
pub(super) struct Fit {
    pub span: Range<usize>,
    pub agrees: usize,
    /// Words of the quote before the first that agrees and after the last.
    pub lost: (usize, usize),
}

/// For every word of `text` that a place can end at: the best place that ends there. A place
/// starts and ends at a word that agrees; a word only one side has costs its letters.
pub(super) fn fits(quote: &[Token], text: &[Token]) -> Vec<Fit> {
    /// The score, the start, and the first word of the quote that agrees.
    type Cell = (isize, usize, Option<usize>);
    let best = |a: Cell, b: Cell| if b.0 > a.0 { b } else { a };
    let n = text.len();
    let mut row: Vec<Cell> = (0..=n).map(|j| (0, j, None)).collect();
    let mut ends: Vec<Option<(Cell, usize)>> = vec![None; n + 1];
    let all: isize = quote.iter().map(|t| t.weight as isize).sum();
    let mut before = 0isize;
    for (i, q) in quote.iter().enumerate() {
        let w = q.weight as isize;
        before += w;
        let mut diagonal = row[0];
        row[0] = (-before, 0, None);
        for (j, t) in text.iter().enumerate() {
            let above = row[j + 1];
            let left = row[j];
            let mut cell = best(
                (above.0 - w, above.1, above.2),
                (left.0 - t.weight as isize, left.1, left.2),
            );
            let agrees = q.agrees(t) as isize;
            if agrees > 0 {
                let with = (diagonal.0 + 2 * agrees, diagonal.1, diagonal.2.or(Some(i)));
                cell = best(cell, with);
                // The words of the quote after this one are lost.
                let end = (with.0 - (all - before), with.1, with.2);
                if ends[j + 1].is_none_or(|(e, _)| end.0 > e.0) {
                    ends[j + 1] = Some((end, quote.len() - i - 1));
                }
            }
            diagonal = above;
            row[j + 1] = cell;
        }
    }
    let fit = |(end, cell): (usize, Option<(Cell, usize)>)| {
        let ((score, start, first), last) = cell?;
        (score > 0 && start < end).then(|| Fit {
            span: start..end,
            agrees: agreement(quote, &text[start..end]),
            lost: (first.unwrap_or(0), last),
        })
    };
    ends.into_iter().enumerate().filter_map(fit).collect()
}
