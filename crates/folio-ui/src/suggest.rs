//! A suggestion as the window shows it (SPEC §7): the words it replaces against its words, and
//! whether «Принять» works now. It does not when the thread's quote is found more than once or
//! not at all (it never widens to the whole block), or when the block changed after it.

use std::ops::Range;

use folio_core::{Document, Found, Suggestion, SuggestionStatus, Thread, byte_range};
use similar::{ChangeTag, TextDiff};

use crate::beside::drawn_at;
use crate::blocks::WORDS;
use crate::motion::wave::Change;

/// Whether a suggestion can be accepted now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gate {
    Open,
    /// The quote with its context is in the block `n` times.
    Ambiguous(usize),
    /// The quote is gone, or the block is.
    Orphaned,
    /// The block changed after the suggestion was made.
    Stale,
    /// Accepted or rejected already.
    Decided(SuggestionStatus),
}

impl Gate {
    pub fn open(&self) -> bool {
        *self == Gate::Open
    }
}

pub fn gate(doc: &Document, thread: &Thread, s: &Suggestion) -> Gate {
    if matches!(s.status, SuggestionStatus::Accepted | SuggestionStatus::Rejected) {
        return Gate::Decided(s.status);
    }
    let Some(block) = doc.block(thread.block()) else {
        return Gate::Orphaned;
    };
    let place = doc.find(&thread.anchor);
    // Words that went to another block took the thread along, not what was proposed for them here.
    let elsewhere = place.block().is_some_and(|at| at != block.id);
    if s.status == SuggestionStatus::Stale || elsewhere || block.content_version() != s.base {
        return Gate::Stale;
    }
    match place {
        Found::Ambiguous { count } => Gate::Ambiguous(count),
        Found::Orphaned => Gate::Orphaned,
        Found::WholeBlock { .. } | Found::At(_) => Gate::Open,
    }
}

/// The words a suggestion replaces: the quote where it is now, the whole block for a thread on
/// the block, else the quote as it was.
pub fn replaced(doc: &Document, thread: &Thread) -> String {
    let Some(block) = doc.block(thread.block()) else {
        return thread.anchor.quote.clone();
    };
    match doc.find(&thread.anchor) {
        Found::WholeBlock { .. } => block.text(),
        Found::At(at) if at.block == block.id => {
            let text = block.anchored_text(&thread.anchor).unwrap_or_default();
            text[byte_range(&text, at.start..at.end)].to_owned()
        }
        _ => thread.anchor.quote.clone(),
    }
}

/// What the acceptance of `s` changes in the words on the page: the key they are drawn at, with the
/// old words and the new ones. `None`: the quote is not in one place, so it changes nothing there.
pub(crate) fn change(doc: &Document, thread: &Thread, s: &Suggestion) -> Option<(String, Change)> {
    let block = doc.block(thread.block())?;
    let (old, new) = (replaced(doc, thread), s.text.clone());
    match doc.find(&thread.anchor) {
        // The whole block is new: its height goes to the new one, and no words stand out.
        Found::WholeBlock { .. } => {
            let (old, new, at) = Default::default();
            Some((format!("{WORDS}{}", block.id), Change { old, new, at }))
        }
        Found::At(at) if at.block == block.id => {
            let text = block.anchored_text(&thread.anchor)?;
            let start = byte_range(&text, at.start..at.end).start;
            let key = match drawn_at(block, &thread.anchor) {
                Some(part) => part.key(),
                None => format!("{WORDS}{}", block.id),
            };
            let at = start..start + new.len();
            Some((key, Change { old, new, at }))
        }
        _ => None,
    }
}

/// A piece of a word diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Same,
    Gone,
    New,
}

/// One line of both texts with the pieces marked, by words: the words a change takes out stand
/// before the words it puts in. Spaces alone between two changes join them into one.
pub fn diff(old: &str, new: &str) -> (String, Vec<(Range<usize>, Piece)>) {
    let d = TextDiff::from_words(old, new);
    // (same words, or the gone and new words of one change)
    let mut parts: Vec<(String, String, bool)> = Vec::new();
    for c in d.iter_all_changes() {
        let same = c.tag() == ChangeTag::Equal;
        if !same && parts.last().is_none_or(|p| p.2) {
            parts.push((String::new(), String::new(), false));
        }
        if same && parts.last().is_none_or(|p| !p.2) {
            parts.push((String::new(), String::new(), true));
        }
        let last = parts.last_mut().expect("pushed");
        match c.tag() {
            ChangeTag::Equal => last.0.push_str(c.value()),
            ChangeTag::Delete => last.0.push_str(c.value()),
            ChangeTag::Insert => last.1.push_str(c.value()),
        }
    }
    let mut joined: Vec<(String, String, bool)> = Vec::new();
    let mut i = 0;
    while i < parts.len() {
        let p = parts[i].clone();
        let between = p.2 && p.0.trim().is_empty() && i > 0 && i + 1 < parts.len();
        match joined.last_mut() {
            Some(last) if between && !last.2 => {
                last.0.push_str(&p.0);
                last.1.push_str(&p.0);
                let next = &parts[i + 1];
                last.0.push_str(&next.0);
                last.1.push_str(&next.1);
                i += 2;
                continue;
            }
            _ => joined.push(p),
        }
        i += 1;
    }
    let mut line = String::new();
    let mut pieces = Vec::new();
    let mut put = |line: &mut String, t: &str, piece: Piece| {
        if !t.is_empty() {
            let at = line.len();
            line.push_str(t);
            pieces.push((at..line.len(), piece));
        }
    };
    for (a, b, same) in joined {
        if same {
            put(&mut line, &a, Piece::Same);
            continue;
        }
        put(&mut line, a.trim_end(), Piece::Gone);
        if !a.trim().is_empty() && !b.trim().is_empty() {
            line.push(' ');
        }
        put(&mut line, b.trim_end(), Piece::New);
        let tail = &b[b.trim_end().len()..];
        put(&mut line, tail, Piece::Same);
    }
    (line, pieces)
}

/// Bytes `at` of the new text in the line of its [`diff`]: the pieces that are the same or new are
/// that text; words taken out may stand between them.
pub(crate) fn in_line(pieces: &[(Range<usize>, Piece)], at: Range<usize>) -> Vec<Range<usize>> {
    let mut from = 0;
    let mut out = Vec::new();
    for (r, _) in pieces.iter().filter(|(_, p)| *p != Piece::Gone) {
        let (start, end) = (at.start.max(from), at.end.min(from + r.len()));
        if start < end {
            out.push(r.start + start - from..r.start + end - from);
        }
        from += r.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces_of(old: &str, new: &str) -> Vec<(String, Piece)> {
        let (line, pieces) = diff(old, new);
        pieces.into_iter().map(|(r, p)| (line[r].to_owned(), p)).collect()
    }

    #[test]
    fn a_change_of_several_words_reads_as_one() {
        let got = pieces_of("рядом с кодом", "в папке docs/plans");
        assert_eq!(
            got,
            vec![
                ("рядом с кодом".to_owned(), Piece::Gone),
                ("в папке docs/plans".to_owned(), Piece::New),
            ]
        );
        assert_eq!(
            diff("рядом с кодом", "в папке docs/plans").0,
            "рядом с кодом в папке docs/plans"
        );
    }

    proptest::proptest! {
        #[test]
        fn a_part_of_the_new_text_is_found_in_the_line(old in "[aбв  ]{0,16}", new in "[aбв  ]{0,16}") {
            let (line, pieces) = diff(&old, &new);
            let all: String = in_line(&pieces, 0..new.len()).into_iter().map(|r| &line[r]).collect();
            proptest::prop_assert_eq!(all, new);
        }
    }

    #[test]
    fn a_diff_keeps_both_texts_in_one_line() {
        let got = pieces_of("храним в SQLite", "храним в файле");
        assert_eq!(
            got,
            vec![
                ("храним в ".to_owned(), Piece::Same),
                ("SQLite".to_owned(), Piece::Gone),
                ("файле".to_owned(), Piece::New),
            ]
        );
    }
}
