//! The places of a quote in one text and how much each agrees with the anchor.

use std::collections::HashSet;
use std::ops::Range;

use super::align::{Fit, SLACK, Side, WORDS_TELL, agreement, fits, side};
use super::shown::{BREAK, Drawn, Kind, Shown, Token, alone, context_tokens, shown, tokens};
use super::{
    EDITED_CONTEXT, EDITED_WORDS, LEAD, LONG_LETTERS, LONG_WORDS, MOVED_CONTEXT, MOVED_EDITED, MOVED_EDITED_LETTERS,
    MOVED_LETTERS, SAME_CONTEXT, SURE_LETTERS,
};
use crate::model::{Anchor, CONTEXT_CHARS, char_range};

/// Both sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Context {
    before: Side,
    after: Side,
}

impl Context {
    fn percent(self) -> usize {
        let of = self.before.of + self.after.of;
        let agrees = self.before.agrees + self.after.agrees;
        (agrees * 100).checked_div(of).unwrap_or(0)
    }

    fn words(self) -> usize {
        self.before.words + self.after.words
    }

    fn words_of(self) -> usize {
        self.before.words_of + self.after.words_of
    }

    /// Enough of all of it agrees, and of every side that has words. With no words around the
    /// quote both edges are the ones of the anchor.
    fn holds(self, least: usize) -> bool {
        let some = self.words_of() > 0;
        let least_of_all = if some { least } else { 100 };
        self.percent() >= least_of_all && self.before.holds(least) && self.after.holds(least)
    }

    /// The same for changed words, and a side with no words, an edge of the text, agrees too.
    fn holds_changed(self, least: usize) -> bool {
        let agrees = |s: Side| s.of == 0 || s.percent() >= least;
        self.holds(least) && agrees(self.before) && agrees(self.after)
    }
}

/// A place the words may be at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// Characters of the source.
    pub start: usize,
    pub end: usize,
    /// The characters of the drawn text.
    drawn: Range<usize>,
    /// The exact words with their whole context.
    pub exact: bool,
    /// The same words, also with other whitespace or markup.
    pub same: bool,
    /// How much the words agree, in percent.
    words: usize,
    /// The context as the anchor keeps it, and up to the edges of its paragraph alone: a
    /// paragraph that moved leaves its neighbours.
    full: Context,
    paragraph: Context,
    /// The anchor has a context to compare.
    known: bool,
    /// The quote is long enough to be its own evidence.
    long: bool,
    /// Letters of the quote.
    letters: usize,
    /// The words that stood beside the quote stand somewhere else, so this is a neighbour that
    /// reads like the quote: by the full context, and by the one of the paragraph.
    left: (bool, bool),
    /// Nearly nothing of the old context is in the text at all: it was written anew.
    anew: bool,
}

impl Candidate {
    pub fn exact(start: usize, end: usize) -> Candidate {
        Candidate {
            start,
            end,
            drawn: 0..0,
            exact: true,
            same: true,
            words: 100,
            full: Context::default(),
            paragraph: Context::default(),
            known: true,
            long: true,
            letters: 0,
            left: (false, false),
            anew: false,
        }
    }

    /// What places are compared by: up to 200.
    pub fn rank(&self) -> usize {
        self.words + (self.full.percent() + self.paragraph.percent()) / 2
    }

    /// It is clearly a better place than `other`.
    pub fn leads(&self, other: &Candidate) -> bool {
        // The edges of a paragraph that was the quote are all it had around it.
        let alone = self.paragraph.words_of() == 0 && self.paragraph.percent() == 100;
        let told = self.words_around() > 0 || self.full.words_of() == 0 || alone;
        self.rank() >= other.rank() + LEAD && (told || self.words > other.words)
    }

    fn context(&self) -> usize {
        self.full.percent().max(self.paragraph.percent())
    }

    /// Letters of words of the context that agree.
    fn words_around(&self) -> usize {
        self.full.words().max(self.paragraph.words())
    }

    /// The context holds a place of the same words. A paragraph that was the quote has only its
    /// edges, and they are enough here.
    fn holds(&self, least: usize) -> bool {
        (!self.left.0 && self.full.holds(least)) || (!self.left.1 && self.paragraph.holds(least))
    }

    /// Good enough in the text the anchor was made in.
    pub fn enough(&self) -> bool {
        if self.same {
            let some = self.full.words_of() == 0 || self.words_around() > 0;
            let around = some && self.context() >= SAME_CONTEXT;
            // The edges of its paragraph are still beside a paragraph that was the quote.
            let left = self.left.0 && self.paragraph.percent() < 100;
            return !self.known || self.letters >= SURE_LETTERS || (!left && (self.long || around || self.anew));
        }
        self.known && self.words >= EDITED_WORDS && !self.left.0 && self.full.holds_changed(EDITED_CONTEXT)
    }

    /// Good enough in another block.
    pub fn moved_enough(&self) -> bool {
        let words = self.words_around();
        let letters = self.letters * self.words / 100 + words;
        if !self.known || letters < MOVED_LETTERS {
            return false;
        }
        if self.same {
            return self.holds(MOVED_CONTEXT);
        }
        self.words >= MOVED_EDITED
            && words >= MOVED_EDITED_LETTERS
            && !self.left.1
            && self.paragraph.holds_changed(EDITED_CONTEXT)
    }

    fn overlaps(&self, r: &Range<usize>) -> bool {
        self.start < r.end && r.start < self.end
    }
}

/// An anchor ready to be looked for.
pub(super) struct Finder<'a> {
    anchor: &'a Anchor,
    quote: Vec<Token>,
    before: Vec<Token>,
    after: Vec<Token>,
    known: bool,
    /// The first and the last word of the context may be cut by its limit.
    cut: (bool, bool),
}

impl<'a> Finder<'a> {
    pub fn new(anchor: &'a Anchor) -> Finder<'a> {
        let long = |s: &str| s.chars().count() >= CONTEXT_CHARS;
        let (p, s) = (&anchor.prefix, &anchor.suffix);
        // A short context is one the edge of the text cut.
        let before = context_tokens(p, anchor.start == p.chars().count() && !long(p));
        let mut after = context_tokens(s, false);
        let is_break = |t: Option<&Token>| t.is_some_and(|t| t.kind == Kind::Break);
        // An anchor that knows nothing around its words does not know of an edge either.
        if !long(s) && !anchor.is_bare() && !is_break(after.last()) {
            after.push(Token::edge(0));
        }
        let mut quote = tokens(&shown(&anchor.quote).chars);
        // The quote ends where the person stopped, not at the end of a paragraph.
        if is_break(quote.last()) && !anchor.quote.ends_with('\n') {
            quote.pop();
        }
        Finder {
            anchor,
            quote,
            before,
            after,
            known: !(p.is_empty() && s.is_empty()),
            cut: (long(p), long(s)),
        }
    }

    fn letters(&self) -> usize {
        self.quote
            .iter()
            .filter(|t| t.kind == Kind::Word)
            .map(|t| t.weight)
            .sum()
    }

    /// Any place in another block could be good enough.
    pub fn may_move(&self) -> bool {
        let around = |t: &[Token]| -> usize { t.iter().filter(|t| t.kind == Kind::Word).map(|t| t.weight).sum() };
        self.letters() + around(&self.before) + around(&self.after) >= MOVED_LETTERS
    }

    /// The places in the text the anchor was made in; places of changed words too when `edited`.
    pub fn here(&self, text: &str, edited: bool) -> Vec<Candidate> {
        let shown = shown(text);
        let words = tokens(&shown.chars);
        let mut out = self.same(text, &shown);
        if edited {
            self.changed(text, &shown, &words, EDITED_WORDS, &mut out);
        }
        self.mark_left(text, true, out.iter_mut());
        let anew = self.left_in(&words) < SAME_CONTEXT;
        out.iter_mut().for_each(|c| c.anew = anew);
        // With no context the same words count only when they are there once. Changed ones count
        // when they are all of the text, as the quote may have been.
        if !self.known {
            for c in &mut out {
                if c.same {
                    (c.full, c.paragraph) = Default::default();
                } else {
                    c.known = c.full.percent() == 100;
                }
            }
        }
        out
    }

    /// How much of the words around the quote are anywhere in the text, in percent.
    fn left_in(&self, words: &[Token]) -> usize {
        let around = || self.before.iter().chain(&self.after).filter(|t| t.kind == Kind::Word);
        let there = |t: &Token| words.iter().map(|w| t.agrees(w)).max().unwrap_or(0);
        let all: usize = around().map(|t| t.weight).sum();
        let left: usize = around().map(there).sum();
        (left * 100).checked_div(all).unwrap_or(0)
    }

    /// The places in the text of another block. `own`: the text the quote is gone from.
    pub fn moved(&self, text: &str, own: Option<&str>) -> Vec<Candidate> {
        let shown = shown(text);
        let words = tokens(&shown.chars);
        let mut out = self.same(text, &shown);
        self.changed(text, &shown, &words, EDITED_WORDS, &mut out);
        for c in &mut out {
            // A quote with no context was a whole text, so it may be a whole paragraph now.
            c.known = self.known || c.paragraph.percent() == 100;
        }
        self.mark_left(text, true, out.iter_mut().filter(|c| !c.same));
        if let Some(own) = own {
            self.mark_left(own, false, out.iter_mut());
        }
        out
    }

    /// Every place with the same words: in the source, then as drawn with any whitespace.
    fn same(&self, text: &str, shown: &Shown) -> Vec<Candidate> {
        let mut out: Vec<Candidate> = Vec::new();
        let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
        let long = self.anchor.quote.chars().count();
        let whole = self.whole_words();
        for start in self.anchor.raw_places(text) {
            let bytes = ends[start]..ends[start + long];
            let first = shown.chars.partition_point(|d| d.2 <= bytes.start);
            let last = shown.chars.partition_point(|d| d.1 < bytes.end).max(first);
            let grown = grown(&shown.chars, first..last, whole);
            let more = grown.len() - (last - first);
            if more == 0 {
                out.push(self.candidate(start..start + long, shown, first..last, 100));
                continue;
            }
            // The words are a part of longer ones here: it is a change of them.
            let r = char_range(text, shown.source(&grown));
            let words = 200 * long / (2 * long + more);
            if !out.iter().any(|c| c.overlaps(&r)) {
                out.push(self.candidate(r, shown, grown, words));
            }
        }
        let quote: String = super::shown::shown(&self.anchor.quote)
            .chars
            .iter()
            .map(|d| d.0)
            .collect();
        for needle in [squeezed(&self.anchor.quote), squeezed(&quote)] {
            for span in spaced_places(&shown.chars, &needle) {
                let r = char_range(text, shown.source(&span));
                if !out.iter().any(|c| c.overlaps(&r)) {
                    out.push(self.candidate(r, shown, span, 100));
                }
            }
        }
        out
    }

    /// The quote starts and ends at the edges of words; not when a part of a word was picked, or
    /// when nothing says so.
    fn whole_words(&self) -> (bool, bool) {
        let ends = |s: &str| s.chars().next_back().is_some_and(in_word);
        let starts = |s: &str| s.chars().next().is_some_and(in_word);
        let (p, q, s) = (&self.anchor.prefix, &self.anchor.quote, &self.anchor.suffix);
        (self.known && starts(q) && !ends(p), self.known && ends(q) && !starts(s))
    }

    /// Places whose words are nearly the quote's, best first, none over another.
    fn changed(&self, text: &str, shown: &Shown, words: &[Token], least: usize, out: &mut Vec<Candidate>) {
        if self.quote.is_empty() || !self.shares(words, least) {
            return;
        }
        let said = no_breaks(&self.quote);
        let mut fits = fits(&self.quote, words);
        fits.sort_by_key(|f| (std::cmp::Reverse(f.agrees), f.span.len(), f.span.start));
        for fit in fits {
            let span = self.trimmed(words, self.widened(words, &fit));
            // The end of a paragraph has no characters, so it alone is no place, and it does not
            // make up for words that are gone: they agree enough without it too.
            let place = &words[span.clone()];
            let agrees = agreement(&self.quote, place)
                .min(agreement(&said, &no_breaks(place)))
                .min(99);
            if agrees < least {
                continue;
            }
            let at = words[span.start].at.start..words[span.end - 1].at.end;
            let r = char_range(text, shown.source(&at));
            if !out.iter().any(|c| c.overlaps(&r)) {
                out.push(self.candidate(r, shown, at, agrees));
            }
        }
    }

    /// `span` with no end of a paragraph at a side where the quote has none: such an end belongs to
    /// the text around the place.
    fn trimmed(&self, words: &[Token], span: Range<usize>) -> Range<usize> {
        let is_break = |t: Option<&Token>| t.is_some_and(|t| t.kind == Kind::Break);
        let Range { mut start, mut end } = span;
        while start < end && is_break(words.get(start)) && !is_break(self.quote.first()) {
            start += 1;
        }
        while start < end && is_break(words.get(end - 1)) && !is_break(self.quote.last()) {
            end -= 1;
        }
        start..end
    }

    /// Enough of the quote's words are in the text at all: a quick look before the slow one.
    fn shares(&self, words: &[Token], least: usize) -> bool {
        let there: HashSet<&str> = words.iter().map(|t| t.text.as_str()).collect();
        let all: usize = self.quote.iter().map(|t| t.weight).sum();
        let found: usize = self
            .quote
            .iter()
            .map(|t| match there.contains(t.text.as_str()) {
                true => t.weight,
                false => words.iter().map(|w| t.agrees(w)).max().unwrap_or(0),
            })
            .sum();
        // The rest of the place is at least the words found: 2 * found / (all + found).
        found > 0 && 200 * found / (all + found) >= least
    }

    /// A place whose first or last words were changed reaches to the context beside them.
    fn widened(&self, words: &[Token], fit: &Fit) -> Range<usize> {
        let Range { mut start, mut end } = fit.span;
        let same = |a: Option<&Token>, b: &Token| a.is_some_and(|a| a.agrees(b) > 0);
        let is_edge = |t: Option<&Token>| t.is_some_and(|t| t.kind == Kind::Break);
        let (first, last) = fit.lost;
        if first > 0 {
            let most = (first + 1).min(start);
            let context = self.before.last();
            match (1..=most).find(|d| same(context, &words[start - d])) {
                Some(d) => start = start - d + 1,
                // The text starts here: its edge is no word.
                None if is_edge(context) && start == most => start = 0,
                None => {}
            }
        }
        if last > 0 {
            let most = (last + 1).min(words.len() - end);
            if let Some(d) = (0..most).find(|d| same(self.after.first(), &words[end + d])) {
                end += d;
            }
        }
        start..end
    }

    /// The full context and the one of the paragraph, against the words before a place (from it
    /// backwards) and after it.
    fn contexts(&self, before: &[Token], after: &[Token]) -> (Context, Context) {
        let back: Vec<&Token> = self.before.iter().rev().collect();
        let on: Vec<&Token> = self.after.iter().collect();
        let near = |t: &[&Token]| t.iter().position(|t| t.kind == Kind::Break).map_or(t.len(), |i| i + 1);
        let context = |b: &[&Token], a: &[&Token]| Context {
            before: side(b, before, self.cut.0 && b.len() == back.len(), true),
            after: side(a, after, self.cut.1 && a.len() == on.len(), false),
        };
        (context(&back, &on), context(&back[..near(&back)], &on[..near(&on)]))
    }

    /// Marks the places whose context stands as well somewhere else in `text`. `inside`: the places
    /// are in this text, so the words beside each of them are its own.
    fn mark_left<'c>(&self, text: &str, inside: bool, places: impl Iterator<Item = &'c mut Candidate>) {
        let mut places = places.peekable();
        if places.peek().is_none() {
            return;
        }
        let mut words = tokens(&shown(text).chars);
        words.insert(0, Token::edge(0));
        words.push(Token::edge(usize::MAX));
        let n = words.len();
        let back: Vec<Token> = words.iter().rev().cloned().collect();
        // What each side of the context is worth at the place between words i - 1 and i.
        let all: Vec<(Context, Context)> = (0..=n).map(|i| self.contexts(&back[n - i..], &words[i..])).collect();
        for c in places {
            let own = inside.then(|| {
                let first = words.iter().skip(1).position(|t| t.at.end > c.drawn.start).unwrap_or(0) + 1;
                let last = words
                    .iter()
                    .rposition(|t| t.at.start < c.drawn.end)
                    .map_or(first, |i| i + 1);
                (first, last)
            });
            // The same words may stand among changed ones; changed words need a context that is
            // nowhere else.
            let (lead, least) = if c.same {
                (LEAD, MOVED_CONTEXT)
            } else {
                (0, EDITED_CONTEXT)
            };
            let better = |there: Side, here: Side| {
                there.words_of >= WORDS_TELL && there.percent() >= (here.percent() + lead).max(least)
            };
            let left = |of: &dyn Fn(&(Context, Context)) -> Context, here: Context| {
                all.iter().enumerate().any(|(i, there)| {
                    let there = of(there);
                    let (before, after) = match own {
                        Some((first, last)) => (i + SLACK < first || i > first, i < last || i > last + SLACK),
                        None => (true, true),
                    };
                    (before && better(there.before, here.before)) || (after && better(there.after, here.after))
                })
            };
            c.left.0 |= left(&|t| t.0, c.full);
            c.left.1 |= left(&|t| t.1, c.paragraph);
        }
    }

    fn candidate(&self, r: Range<usize>, shown: &Shown, span: Range<usize>, words: usize) -> Candidate {
        let count = self.quote.iter().filter(|t| t.kind == Kind::Word).count();
        let letters = self.letters();
        // As much of the text as the context can be compared with, by characters.
        let most = 3 * CONTEXT_CHARS + self.anchor.prefix.len().max(self.anchor.suffix.len());
        let from = span.start.saturating_sub(most);
        let to = (span.end + most).min(shown.chars.len());
        let mut before = tokens(&shown.chars[from..span.start]);
        if from == 0 && before.first().is_none_or(|t| t.kind != Kind::Break) {
            before.insert(0, Token::edge(0));
        }
        let mut after = tokens(&shown.chars[span.end..to]);
        if to == shown.chars.len() && after.last().is_none_or(|t| t.kind != Kind::Break) {
            after.push(Token::edge(0));
        }
        before.reverse();
        let (full, paragraph) = self.contexts(&before, &after);
        Candidate {
            start: r.start,
            end: r.end,
            drawn: span,
            exact: false,
            same: words == 100,
            words,
            full,
            paragraph,
            known: self.known,
            long: count >= LONG_WORDS && letters >= LONG_LETTERS,
            letters,
            left: (false, false),
            anew: false,
        }
    }
}

/// The words and signs of `tokens`.
fn no_breaks(tokens: &[Token]) -> Vec<Token> {
    tokens.iter().filter(|t| t.kind != Kind::Break).cloned().collect()
}

/// A letter of a word that has more than one.
fn in_word(c: char) -> bool {
    (c.is_alphanumeric() || c == '_') && !alone(c)
}

/// `span` with the rest of the words it cuts, at the sides `whole` names.
fn grown(chars: &[Drawn], span: Range<usize>, whole: (bool, bool)) -> Range<usize> {
    let letter = |d: &&Drawn| in_word(d.0);
    let before = chars[..span.start].iter().rev().take_while(letter).count();
    let after = chars[span.end..].iter().take_while(letter).count();
    let some = |on: bool, n: usize| if on && !span.is_empty() { n } else { 0 };
    span.start - some(whole.0, before)..span.end + some(whole.1, after)
}

/// `s` with every run of whitespace as one space, none at the ends.
fn squeezed(s: &str) -> Vec<char> {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect()
}

/// Where `needle` is in a drawn text, with any whitespace for a space of it.
fn spaced_places(shown: &[Drawn], needle: &[char]) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    let space = |c: char| c.is_whitespace() || c == BREAK;
    let fit = |start: usize| {
        let mut at = start;
        for &c in needle {
            if c == ' ' {
                let from = at;
                while shown.get(at).is_some_and(|d| space(d.0)) {
                    at += 1;
                }
                if at == from {
                    return None;
                }
            } else {
                shown.get(at).filter(|d| d.0 == c)?;
                at += 1;
            }
        }
        Some(start..at)
    };
    (0..shown.len()).filter_map(fit).collect()
}
