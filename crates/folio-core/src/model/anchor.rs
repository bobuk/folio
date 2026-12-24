//! Where a thread points in its block (SPEC §2, CM decision 257): positions count
//! characters in the block's text at the time; after a rewrite the quote is the source
//! of truth and its context tells repeated quotes apart. How it is found is [`crate::lookup`].
//! An anchor never widens to the whole block: a quote that is gone is `orphaned`, one found
//! more than once is `ambiguous`.
//!
//! An anchor with a [`Part`] is on one part of a decision and counts characters in the text of
//! that part; `Block::resolve` reads it there and nowhere else. With no part an anchor is on
//! the words of the block, for a decision those of its answer, as before parts were there.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::Part;

/// How many characters of context an anchor keeps on each side.
pub const CONTEXT_CHARS: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub block: String,
    /// The words; empty for a thread on the whole block.
    #[serde(default)]
    pub quote: String,
    /// Up to 24 characters before the quote.
    #[serde(default)]
    pub prefix: String,
    /// Up to 24 characters after the quote.
    #[serde(default)]
    pub suffix: String,
    /// Character offsets in the text at the time.
    #[serde(default)]
    pub start: usize,
    #[serde(default)]
    pub end: usize,
    /// The part of a decision the quote is in; `None`: the words of the block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
}

/// Where an anchor is in the current text of its block.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Resolution {
    /// The thread is about the whole block.
    WholeBlock,
    /// The quote is at these characters.
    Resolved { start: usize, end: usize },
    /// The quote with its context is there `count` times.
    Ambiguous { count: usize },
    /// The quote is not there, or not with enough agreement.
    Orphaned,
}

/// One place of the quote and whether its context is there.
struct Place {
    start: usize,
    /// All of the prefix is there; one shorter than the limit is the start of the text.
    whole_before: bool,
    /// All of the suffix is there; one shorter than the limit is the end of the text.
    whole_after: bool,
}

impl Anchor {
    /// A thread on the whole block.
    pub fn whole(block: &str) -> Anchor {
        Anchor {
            block: block.to_string(),
            quote: String::new(),
            prefix: String::new(),
            suffix: String::new(),
            start: 0,
            end: 0,
            part: None,
        }
    }

    /// The anchor of characters `start..end` of `text`; `None` when the range is empty
    /// or outside the text.
    pub fn capture(block: &str, text: &str, start: usize, end: usize) -> Option<Anchor> {
        let chars: Vec<char> = text.chars().collect();
        if start >= end || end > chars.len() {
            return None;
        }
        let from = start.saturating_sub(CONTEXT_CHARS);
        let to = (end + CONTEXT_CHARS).min(chars.len());
        Some(Anchor {
            block: block.to_string(),
            quote: chars[start..end].iter().collect(),
            prefix: chars[from..start].iter().collect(),
            suffix: chars[end..to].iter().collect(),
            start,
            end,
            part: None,
        })
    }

    /// The anchor of characters `start..end` of `text`, the text of `part`.
    pub fn capture_part(block: &str, part: Part, text: &str, start: usize, end: usize) -> Option<Anchor> {
        let anchor = Anchor::capture(block, text, start, end)?;
        Some(Anchor {
            part: Some(part),
            ..anchor
        })
    }

    pub fn is_whole_block(&self) -> bool {
        self.quote.is_empty() && self.part.is_none()
    }

    /// Nothing is known of what stood around the words: CM's comments and old files keep no
    /// context. Only at the start of a text can an anchor with none be a whole text.
    pub(crate) fn is_bare(&self) -> bool {
        self.prefix.is_empty() && self.suffix.is_empty() && self.start > 0
    }

    fn places(&self, text: &str) -> Vec<Place> {
        let chars: Vec<char> = text.chars().collect();
        let quote: Vec<char> = self.quote.chars().collect();
        let prefix: Vec<char> = self.prefix.chars().collect();
        let suffix: Vec<char> = self.suffix.chars().collect();
        if quote.is_empty() {
            return Vec::new();
        }
        let agree = |a: &mut dyn Iterator<Item = (&char, &char)>| a.take_while(|(a, b)| a == b).count();
        // A short prefix cut by the start of the text, not one a person wrote short.
        let from_start = prefix.len() < CONTEXT_CHARS && self.start == prefix.len();
        (0..chars.len().saturating_sub(quote.len()) + 1)
            .filter(|&i| chars.get(i..i + quote.len()) == Some(&quote[..]))
            .map(|start| {
                let end = start + quote.len();
                let before = agree(&mut chars[..start].iter().rev().zip(prefix.iter().rev()));
                let after = agree(&mut chars[end..].iter().zip(&suffix));
                Place {
                    start,
                    whole_before: before == prefix.len() && (!from_start || start == before),
                    whole_after: after == suffix.len() && (suffix.len() >= CONTEXT_CHARS || end + after == chars.len()),
                }
            })
            .collect()
    }

    /// Every place of the exact quote in the source of `text`, by its first character.
    pub(crate) fn raw_places(&self, text: &str) -> Vec<usize> {
        self.places(text).into_iter().map(|p| p.start).collect()
    }

    /// The places of the exact quote whose whole context is there on both sides; none when no
    /// context is known, as the end of a text would pass for one.
    pub(crate) fn whole_places(&self, text: &str) -> Vec<usize> {
        if self.is_bare() {
            return Vec::new();
        }
        let whole = |p: &Place| p.whole_before && p.whole_after;
        self.places(text).into_iter().filter(whole).map(|p| p.start).collect()
    }

    fn at(&self, start: usize) -> Resolution {
        Resolution::Resolved {
            start,
            end: start + self.quote.chars().count(),
        }
    }

    /// The one place the context names.
    fn known(&self, places: &[Place]) -> Option<Resolution> {
        if self.prefix.is_empty() && self.suffix.is_empty() {
            return None;
        }
        let one = |keep: &dyn Fn(&&Place) -> bool| {
            let mut found = places.iter().filter(|p| keep(p));
            (found.next().map(|p| p.start), found.count())
        };
        match one(&|p| p.whole_before && p.whole_after) {
            (Some(start), 0) => Some(self.at(start)),
            (Some(_), _) => None,
            (None, _) => match one(&|p| p.whole_before || p.whole_after) {
                (Some(start), 0) => Some(self.at(start)),
                _ => None,
            },
        }
    }

    /// Finds words picked in an older text of a part in its text now: only where their context
    /// names one place. Offsets of the older text and a lone look-alike do not count, so a
    /// question never lands on other words than the person picked.
    pub(crate) fn follow(&self, text: &str) -> Resolution {
        let places = self.places(text);
        match self.known(&places) {
            Some(found) => found,
            None if places.len() > 1 => Resolution::Ambiguous { count: places.len() },
            None => Resolution::Orphaned,
        }
    }

    /// Finds the quote in `text`, the words it was made in (of a block, or of its part: see
    /// `Block::resolve`), by the rules of [`crate::lookup`]. The offsets of the anchor never
    /// choose between two places.
    pub fn resolve(&self, text: &str) -> Resolution {
        crate::lookup::in_text(self, text, true)
    }
}

/// The bytes of characters `r` of `s` (the UI selects bytes, anchors count characters).
pub fn byte_range(s: &str, r: Range<usize>) -> Range<usize> {
    let at = |n: usize| s.char_indices().nth(n).map_or(s.len(), |(i, _)| i);
    at(r.start)..at(r.end)
}

/// The characters of bytes `r` of `s`.
pub fn char_range(s: &str, r: Range<usize>) -> Range<usize> {
    let to = |i: usize| s.get(..i.min(s.len())).map_or(0, |p| p.chars().count());
    to(r.start)..to(r.end)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;
    use crate::model::PartKind;

    fn quote_of(text: &str, r: &Resolution) -> String {
        match r {
            Resolution::Resolved { start, end } => text.chars().skip(*start).take(end - start).collect(),
            other => panic!("not resolved: {other:?}"),
        }
    }

    #[test]
    fn positions_count_characters() {
        let a = Anchor::capture("p1", "Храним историю Доски", 7, 14).unwrap();
        assert_eq!(a.quote, "историю");
        assert_eq!(a.prefix, "Храним ");
        assert_eq!(a.suffix, " Доски");
    }

    #[test]
    fn a_rewrite_keeps_the_quote_as_the_source_of_truth() {
        let a = Anchor::capture("p1", "Keep the board in SQLite.", 9, 14).unwrap();
        let moved = "We will keep the board in SQLite.";
        assert_eq!(quote_of(moved, &a.resolve(moved)), "board");
    }

    #[rstest]
    #[case("Keep the log in a file.", Resolution::Orphaned)]
    #[case("the board here, the board there", Resolution::Ambiguous { count: 2 })]
    fn a_lost_or_repeated_quote_never_widens_to_the_block(#[case] text: &str, #[case] want: Resolution) {
        let mut a = Anchor::capture("p1", "board", 0, 5).unwrap();
        a.start = 40;
        assert_eq!(a.resolve(text), want);
    }

    #[test]
    fn context_tells_repeated_quotes_apart() {
        let text = "a board of wood, a board of stone";
        let a = Anchor::capture("p1", text, 19, 24).unwrap();
        let edited = format!("Here: {text}");
        assert_eq!(a.resolve(&edited), Resolution::Resolved { start: 25, end: 30 });
    }

    #[test]
    fn no_quote_is_the_whole_block() {
        assert_eq!(Anchor::whole("p1").resolve("anything"), Resolution::WholeBlock);
        assert!(Anchor::capture("p1", "abc", 2, 2).is_none());
        assert!(Anchor::capture("p1", "abc", 1, 4).is_none());
    }

    #[test]
    fn characters_and_bytes_round_trip() {
        let s = "аб**в**";
        assert_eq!(byte_range(s, 1..3), 2..5);
        assert_eq!(char_range(s, 2..5), 1..3);
    }

    proptest! {
        #[test]
        fn an_anchor_on_unchanged_text_resolves_where_it_was(
            text in "[ab ]{1,40}", a in 0usize..40, b in 0usize..40,
        ) {
            let n = text.chars().count();
            let (start, end) = (a.min(b) % n, (a.max(b) % n) + 1);
            prop_assume!(start < end);
            let anchor = Anchor::capture("p1", &text, start, end).unwrap();
            prop_assert_eq!(anchor.resolve(&text), Resolution::Resolved { start, end });
            let anchor = Anchor::capture_part("p1", Part::of(PartKind::Reason), &text, start, end).unwrap();
            prop_assert_eq!(anchor.resolve(&text), Resolution::Resolved { start, end });
        }
    }
}
