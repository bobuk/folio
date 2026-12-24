//! What a person reads when they open a change (SPEC §7): the block they read last beside the one
//! that is there now, as words that went, came or stayed. Only words: nothing here draws, and
//! nothing here can be pressed.

use std::ops::Range;

use folio_core::{Body, Choice, Passage, Question, pair_options};

pub use super::table::{Row, Table};
use super::table::{align, same_table, tables};
use crate::suggest::{self, Piece};

/// One line of both versions with its pieces marked ([`suggest::diff`]).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Words {
    pub line: String,
    pub pieces: Vec<(Range<usize>, Piece)>,
}

/// A part of a text: its words, or a table drawn as one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chunk {
    Words(Words),
    Table(Table),
}

/// An option in one version or in both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionPair {
    pub piece: Piece,
    pub label: Words,
    pub text: Vec<Chunk>,
}

/// A part of a block, in the order a block has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Heading(Words),
    Text(Vec<Chunk>),
    Question(Vec<Chunk>),
    Options(Vec<OptionPair>),
    Recommended(Words),
    Choice(Words),
    Reason(Vec<Chunk>),
}

/// Two versions of a block, part by part; a part neither has is not here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub parts: Vec<Part>,
}

impl Words {
    pub fn between(was: &str, now: &str) -> Words {
        let (line, pieces) = suggest::diff(was, now);
        Words { line, pieces }
    }

    /// Words of one version only.
    pub fn whole(words: &str, piece: Piece) -> Words {
        match piece {
            Piece::Gone => Words::between(words, ""),
            Piece::New => Words::between("", words),
            Piece::Same => Words::between(words, words),
        }
    }

    /// One answer in the place of another: whole, also when both have the same words.
    fn instead(was: &str, now: &str) -> Words {
        let mut out = Words::whole(was, Piece::Gone);
        out.line.push(' ');
        let at = out.line.len();
        let new = Words::whole(now, Piece::New);
        out.line.push_str(&new.line);
        out.pieces
            .extend(new.pieces.into_iter().map(|(r, p)| (r.start + at..r.end + at, p)));
        out
    }

    pub fn changed(&self) -> bool {
        self.pieces.iter().any(|(_, p)| *p != Piece::Same)
    }

    pub fn is_empty(&self) -> bool {
        self.line.trim().is_empty()
    }

    /// The words of one kind, piece by piece.
    pub fn of(&self, piece: Piece) -> Vec<&str> {
        let mine = self.pieces.iter().filter(|(_, p)| *p == piece);
        mine.map(|(r, _)| &self.line[r.clone()]).collect()
    }

    /// Where `letters` letters of one version end in the line; the pieces of `other` are not of it.
    fn place(&self, letters: usize, other: Piece) -> usize {
        let mut left = letters;
        for (r, _) in self.pieces.iter().filter(|(_, p)| *p != other) {
            for (i, c) in self.line[r.clone()].char_indices() {
                if left == 0 {
                    return r.start + i;
                }
                if !c.is_whitespace() {
                    left -= 1;
                    if left == 0 {
                        return r.start + i + c.len_utf8();
                    }
                }
            }
        }
        if letters == 0 { 0 } else { self.line.len() }
    }

    /// The words before byte `at` and the ones after it.
    fn cut(self, at: usize) -> (Words, Words) {
        let side = |from: usize, to: usize| Words {
            line: self.line[from..to].to_owned(),
            pieces: self
                .pieces
                .iter()
                .map(|(r, p)| (r.start.clamp(from, to) - from..r.end.clamp(from, to) - from, *p))
                .filter(|(r, _)| !r.is_empty())
                .collect(),
        };
        (side(0, at), side(at, self.line.len()))
    }

    /// Without the empty lines around a table.
    fn trimmed(self) -> Words {
        let start = self.line.len() - self.line.trim_start_matches(['\n', '\r']).len();
        let (_, rest) = self.cut(start);
        let end = rest.line.trim_end().len();
        rest.cut(end).0
    }

    /// As a part of a text, when it has words.
    fn chunk(self) -> Option<Chunk> {
        let words = self.trimmed();
        (!words.is_empty()).then_some(Chunk::Words(words))
    }
}

fn letters(t: &str) -> usize {
    t.chars().filter(|c| !c.is_whitespace()).count()
}

/// Two versions of a Markdown text: its words as one line, its tables cell by cell in their places.
pub fn text(was: &str, now: &str) -> Vec<Chunk> {
    let (old, new) = (tables(was), tables(now));
    if old.is_empty() && new.is_empty() {
        let words = Words::between(was, now);
        return if words.is_empty() {
            Vec::new()
        } else {
            vec![Chunk::Words(words)]
        };
    }
    let pairs = align(old.len(), new.len(), |i, j| same_table(&old[i], &new[j]));
    let mut out = Vec::new();
    let mut from = (0, 0);
    // The tables since the last pair that are in one version only.
    let mut alone: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    for pair in pairs.into_iter().map(Some).chain([None]) {
        let to = match pair {
            Some((Some(i), Some(j))) => (old[i].at.start, new[j].at.start),
            Some(one) => {
                alone.push(one);
                continue;
            }
            None => (was.len(), now.len()),
        };
        let gone = alone.iter().filter_map(|p| Some(&old[p.0?])).collect::<Vec<_>>();
        let came = alone.iter().filter_map(|p| Some(&new[p.1?])).collect::<Vec<_>>();
        alone.clear();
        between(&mut out, (was, from.0..to.0, &gone), (now, from.1..to.1, &came));
        if let Some((Some(i), Some(j))) = pair {
            out.push(Chunk::Table(Table::between(&old[i], &new[j])));
            from = (old[i].at.end, new[j].at.end);
        }
    }
    out
}

type Side<'a> = (&'a str, Range<usize>, &'a [&'a super::table::Source]);

/// The words between two tables that are in both versions; a table only one version has cuts them
/// where it stands in that version.
fn between(out: &mut Vec<Chunk>, was: Side, now: Side) {
    // The words with no tables, and the letters before each table.
    let words = |(text, at, tables): &Side| {
        let (mut prose, mut cuts, mut from) = (String::new(), Vec::new(), at.start);
        for t in *tables {
            prose.push_str(&text[from..t.at.start]);
            cuts.push(letters(&prose));
            from = t.at.end;
        }
        prose.push_str(&text[from..at.end]);
        (prose, cuts)
    };
    let ((a, gone), (b, came)) = (words(&was), words(&now));
    let line = Words::between(&a, &b);
    let gone = gone
        .iter()
        .zip(was.2)
        .map(|(n, t)| (line.place(*n, Piece::New), *t, Piece::Gone));
    let came = came
        .iter()
        .zip(now.2)
        .map(|(n, t)| (line.place(*n, Piece::Gone), *t, Piece::New));
    let mut cuts: Vec<_> = gone.chain(came).collect();
    cuts.sort_by_key(|(at, ..)| *at);
    let (mut rest, mut from) = (line, 0);
    for (at, table, piece) in cuts {
        let (before, after) = rest.cut(at - from);
        out.extend(before.chunk());
        out.push(Chunk::Table(Table::whole(table, piece)));
        (rest, from) = (after, at);
    }
    out.extend(rest.chunk());
}

impl Comparison {
    /// The versions of a block: what was read last and what is there now, either may be missing.
    pub fn of(was: Option<&Passage>, now: Option<&Passage>) -> Comparison {
        let heading = |p: Option<&Passage>| p.and_then(|p| p.heading.clone()).unwrap_or_default();
        let title = Words::between(&heading(was), &heading(now));
        let mut parts = Vec::new();
        if !title.is_empty() {
            parts.push(Part::Heading(title));
        }
        match (was.map(|p| &p.body), now.map(|p| &p.body)) {
            (Some(Body::Text(a)), Some(Body::Text(b))) => parts.extend(words_of(a, b)),
            (Some(Body::Decision(a)), Some(Body::Decision(b))) => decision(&mut parts, a, b),
            (was, now) => {
                match was {
                    Some(Body::Text(t)) => parts.extend(words_of(t, "")),
                    Some(Body::Decision(q)) => decision(&mut parts, q, &Question::default()),
                    None => {}
                }
                match now {
                    Some(Body::Text(t)) => parts.extend(words_of("", t)),
                    Some(Body::Decision(q)) => decision(&mut parts, &Question::default(), q),
                    None => {}
                }
            }
        }
        Comparison { parts }
    }

    /// Some word went or came; without one only spaces or marks of Markdown did.
    pub fn changed(&self) -> bool {
        self.parts.iter().any(Part::changed)
    }
}

fn words_of(was: &str, now: &str) -> Option<Part> {
    let chunks = text(was, now);
    (!chunks.is_empty()).then_some(Part::Text(chunks))
}

fn decision(parts: &mut Vec<Part>, was: &Question, now: &Question) {
    let words = |a: &str, b: &str, part: fn(Vec<Chunk>) -> Part| {
        let chunks = text(a, b);
        (!chunks.is_empty()).then(|| part(chunks))
    };
    parts.extend(words(&was.question, &now.question, Part::Question));
    let pairs = pair_options(&was.options, &now.options).into_iter().map(|(i, j)| {
        let (a, b) = (i.map(|i| &was.options[i]), j.map(|j| &now.options[j]));
        let words = |f: fn(&folio_core::DecisionOption) -> &String| (a.map_or("", |o| f(o)), b.map_or("", |o| f(o)));
        let ((a_label, b_label), (a_text, b_text)) = (words(|o| &o.label), words(|o| &o.text));
        OptionPair {
            piece: match (i, j) {
                (Some(_), None) => Piece::Gone,
                (None, _) => Piece::New,
                _ => Piece::Same,
            },
            label: Words::between(a_label, b_label),
            text: text(a_text, b_text),
        }
    });
    let pairs: Vec<_> = pairs.collect();
    if !pairs.is_empty() {
        parts.push(Part::Options(pairs));
    }
    let answer = |a: &Option<Choice>, b: &Option<Choice>| {
        let said = |c: &Option<Choice>| match c {
            Some(Choice::Option(t) | Choice::Own(t)) => t.clone(),
            None => String::new(),
        };
        let (was_said, now_said) = (said(a), said(b));
        // Another choice is not the first one in other words.
        let other = a.is_some() && b.is_some() && !was.same_choice(a, now, b);
        let words = if other {
            Words::instead(&was_said, &now_said)
        } else {
            Words::between(&was_said, &now_said)
        };
        (!words.is_empty()).then_some(words)
    };
    parts.extend(answer(&was.recommended, &now.recommended).map(Part::Recommended));
    parts.extend(answer(&was.choice, &now.choice).map(Part::Choice));
    parts.extend(words(&was.reason, &now.reason, Part::Reason));
}

impl Chunk {
    pub fn changed(&self) -> bool {
        match self {
            Chunk::Words(w) => w.changed(),
            Chunk::Table(t) => t.changed(),
        }
    }
}

impl Part {
    pub fn changed(&self) -> bool {
        match self {
            Part::Heading(w) | Part::Recommended(w) | Part::Choice(w) => w.changed(),
            Part::Text(c) | Part::Question(c) | Part::Reason(c) => c.iter().any(Chunk::changed),
            Part::Options(all) => all
                .iter()
                .any(|o| o.piece != Piece::Same || o.label.changed() || o.text.iter().any(Chunk::changed)),
        }
    }
}

/// Where a reader of `now` sees that it is not `was`: the bytes that came, and beside words that
/// went with nothing in their place the word before them, else the one after.
pub(crate) fn places(was: &str, now: &str) -> Vec<Range<usize>> {
    let (_, pieces) = suggest::diff(was, now);
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut from = 0;
    for (i, (r, piece)) in pieces.iter().enumerate() {
        match piece {
            Piece::Same => from += r.len(),
            Piece::New => {
                out.push(from..from + r.len());
                from += r.len();
            }
            Piece::Gone if pieces.get(i + 1).is_some_and(|(_, p)| *p == Piece::New) => {}
            Piece::Gone => out.extend(word_at(now, from)),
        }
    }
    out
}

/// The word that ends before byte `at`, else the one that starts after it.
fn word_at(t: &str, at: usize) -> Option<Range<usize>> {
    let end = t[..at].trim_end().len();
    if end > 0 {
        let start = t[..end]
            .rfind(char::is_whitespace)
            .map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8));
        return Some(start..end);
    }
    let start = t.len() - t[at..].trim_start().len();
    let end = t[start..].find(char::is_whitespace).map_or(t.len(), |n| start + n);
    (start < end).then_some(start..end)
}
