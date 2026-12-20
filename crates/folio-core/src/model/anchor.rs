//! Where a thread points in its block (SPEC §2, CM decision 257): positions count
//! characters in the block's text at the time; after a rewrite the quote is the source
//! of truth and its context tells repeated quotes apart. An anchor never widens to the whole block: a quote
//! that is gone is `orphaned`, one found more than once is `ambiguous`.

use std::ops::Range;

use serde::{Deserialize, Serialize};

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
    /// The quote is not there.
    Orphaned,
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
        })
    }

    pub fn is_whole_block(&self) -> bool {
        self.quote.is_empty()
    }

    /// Finds the quote in `text`. One place resolves. Of several, the context decides:
    /// the places whose prefix and suffix agree with the most characters win; of those,
    /// one alone resolves, and the one at the anchor's own offsets wins a tie (the text
    /// there did not move). Otherwise the anchor is ambiguous.
    pub fn resolve(&self, text: &str) -> Resolution {
        if self.is_whole_block() {
            return Resolution::WholeBlock;
        }
        let chars: Vec<char> = text.chars().collect();
        let quote: Vec<char> = self.quote.chars().collect();
        let prefix: Vec<char> = self.prefix.chars().collect();
        let suffix: Vec<char> = self.suffix.chars().collect();
        let found: Vec<usize> = (0..chars.len().saturating_sub(quote.len()) + 1)
            .filter(|&i| chars.get(i..i + quote.len()) == Some(&quote[..]))
            .collect();
        let score = |i: usize| {
            let before = chars[..i]
                .iter()
                .rev()
                .zip(prefix.iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            let after = chars[i + quote.len()..]
                .iter()
                .zip(&suffix)
                .take_while(|(a, b)| a == b)
                .count();
            before + after
        };
        let best = found.iter().map(|&i| score(i)).max().unwrap_or(0);
        let best: Vec<usize> = found.into_iter().filter(|&i| score(i) == best).collect();
        let at = |start: usize| Resolution::Resolved {
            start,
            end: start + quote.len(),
        };
        match best.as_slice() {
            [] => Resolution::Orphaned,
            [one] => at(*one),
            many if many.contains(&self.start) => at(self.start),
            many => Resolution::Ambiguous { count: many.len() },
        }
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
        }
    }
}
