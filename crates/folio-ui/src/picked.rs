//! Words picked in a decision whose parts are drawn as Markdown (SPEC §7): the part and the
//! option come from the key of the text, the characters from its Markdown. A selection over two
//! parts is none of them.

use std::ops::Range;

use folio_core::{CharRange, Decision, Document, Part, PartKind, PartRange, PartText, char_range};
use rune::{SelectedText, TextSelection};
use rune_kit::markdown::Rendered;

use crate::{leaves, pieces};

/// The key of a part's Markdown starts with it: `part-<kind>-<option>-<block>`.
const PART: &str = "part-";

/// A part of a decision as drawn: an option by its place now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub block: String,
    pub kind: PartKind,
    pub option: Option<usize>,
}

impl Drawn {
    pub fn key(&self) -> String {
        let option = self.option.map_or("x".to_owned(), |i| i.to_string());
        format!("{PART}{}-{option}-{}", self.kind, self.block)
    }

    fn of_key(key: &str) -> Option<Drawn> {
        let mut parts = key.strip_prefix(PART)?.splitn(3, '-');
        let kind = parts.next()?.parse().ok()?;
        let option = parts.next()?.parse().ok();
        Some(Drawn {
            block: parts.next()?.to_owned(),
            kind,
            option,
        })
    }

    /// The part a drawn text is in, and the rest of its path under the part's key.
    pub(crate) fn of_path(path: &str) -> Option<(Drawn, &str)> {
        let mut at = 0;
        for part in path.split('/') {
            at += part.len() + 1;
            if let Some(d) = Drawn::of_key(part) {
                return Some((d, path.get(at..).unwrap_or("")));
            }
        }
        None
    }

    /// The words of the part in `d`.
    pub fn text<'a>(&self, d: &'a Decision) -> Option<&'a str> {
        match self.option {
            Some(i) => d.options.get(i)?.part(self.kind),
            None => match d.part_text(&Part::of(self.kind)) {
                PartText::Text(t) => Some(t),
                _ => None,
            },
        }
    }
}

/// What a selection over a page with parts means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    /// It touches no part of a decision.
    NoPart,
    /// It goes over more than one part of a decision.
    Across,
    /// It goes over a part and another block: such a selection only copies.
    Blocks,
    /// Its place in the part is not clear (drawn from something the source does not say).
    Unclear,
    /// Words of one part.
    Words { block: String, words: PartRange },
}

/// Some of the selected words are in a part of a decision.
pub fn in_parts(sel: &TextSelection) -> bool {
    sel.texts().iter().any(|t| Drawn::of_path(t.path()).is_some())
}

/// The words of `sel` in the document it was drawn from; `drawn` gives the whole of a drawn
/// text by its path.
pub fn picked<'a>(sel: &TextSelection, doc: &Document, drawn: impl Fn(&str) -> Option<&'a str>) -> Picked {
    let texts: Vec<_> = sel.texts().iter().filter(|t| !t.text().trim().is_empty()).collect();
    let parts: Vec<_> = texts.iter().map(|t| Drawn::of_path(t.path())).collect();
    let Some((at, _)) = parts.iter().flatten().next() else {
        return Picked::NoPart;
    };
    let all = |same: &dyn Fn(&Drawn) -> bool| parts.iter().all(|p| p.as_ref().is_some_and(|(d, _)| same(d)));
    if !all(&|d| d.block == at.block) {
        return Picked::Blocks;
    }
    if !all(&|d| d == at) {
        return Picked::Across;
    }
    let decision = doc.block(&at.block).and_then(|b| b.content.decision());
    match decision.and_then(|d| in_part(at, d, &texts, drawn)) {
        Some(words) => Picked::Words {
            block: at.block.clone(),
            words,
        },
        None => Picked::Unclear,
    }
}

/// The characters of the selected `texts`, all drawn from the part `at` of `d`.
pub(crate) fn in_part<'a>(
    at: &Drawn,
    d: &Decision,
    texts: &[&SelectedText],
    drawn: impl Fn(&str) -> Option<&'a str>,
) -> Option<PartRange> {
    let src = at.text(d)?;
    let place = |t: &SelectedText| source(src, Drawn::of_path(t.path())?.1, t, drawn(t.path())?);
    let r = char_range(src, place(texts.first()?)?.start..place(texts.last()?)?.end);
    if r.start >= r.end {
        return None;
    }
    let range = CharRange {
        start: r.start,
        end: r.end,
    };
    match at.option {
        Some(i) => PartRange::of_option(d, at.kind, i, range),
        None => PartRange::new(d, at.kind, range),
    }
}

/// What a selection over the words of text blocks means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InText {
    /// It touches no block's words.
    Nothing,
    /// It goes over more than one block.
    Blocks,
    /// Words of one block; `None`: which ones in its source is not clear.
    Words { block: String, range: Option<CharRange> },
}

/// The words of `sel` in the text of its block, also when the block is drawn in pieces.
pub(crate) fn in_text<'a>(sel: &TextSelection, doc: &Document, drawn: impl Fn(&str) -> Option<&'a str>) -> InText {
    let texts: Vec<_> = sel.texts().iter().filter(|t| !t.text().trim().is_empty()).collect();
    let places: Vec<_> = texts.iter().map(|t| pieces::of_path(t.path())).collect();
    let Some(id) = places.iter().flatten().map(|p| p.0).next() else {
        return InText::Nothing;
    };
    if !places.iter().all(|p| p.as_ref().is_some_and(|p| p.0 == id)) {
        return InText::Blocks;
    }
    let Some(full) = doc.block(id).map(|b| b.text()) else {
        return InText::Nothing;
    };
    let range = in_words(&full, &texts, drawn);
    InText::Words {
        block: id.to_owned(),
        range,
    }
}

/// The characters of the selected `texts` in `full`, the text of the block they are drawn from,
/// whole or in pieces.
pub(crate) fn in_words<'a>(
    full: &str,
    texts: &[&SelectedText],
    drawn: impl Fn(&str) -> Option<&'a str>,
) -> Option<CharRange> {
    let place = |t: &SelectedText| {
        let (_, piece, rest) = pieces::of_path(t.path())?;
        let piece = piece.unwrap_or(0..full.len());
        let r = source(full.get(piece.clone())?, rest, t, drawn(t.path())?)?;
        Some(piece.start + r.start..piece.start + r.end)
    };
    let (start, end) = (place(texts.first()?)?.start, place(texts.last()?)?.end);
    if start >= end {
        return None;
    }
    let r = char_range(full, start..end);
    Some(CharRange {
        start: r.start,
        end: r.end,
    })
}

/// What Rune draws around inline code and leaves out of [`Rendered::texts`]: thin spaces, marks
/// of the direction, places a line may break at.
const PADS: [char; 4] = ['\u{202f}', '\u{200b}', '\u{2066}', '\u{2069}'];

/// Bytes `range` of the drawn text as bytes of `shown`, the same text without its pads. `None`:
/// the two are not one text.
fn unpadded(drawn: &str, shown: &str, range: &Range<usize>) -> Option<Range<usize>> {
    let (mut start, mut end) = (None, None);
    let mut rest = shown.char_indices().peekable();
    for (at, c) in drawn.char_indices().chain([(drawn.len(), '\0')]) {
        let place = rest.peek().map_or(shown.len(), |&(i, _)| i);
        if at == range.start {
            start = Some(place);
        }
        if at == range.end {
            end = Some(place);
        }
        if at < drawn.len() && rest.next_if(|&(_, s)| s == c).is_none() && !PADS.contains(&c) {
            return None;
        }
    }
    if rest.next().is_some() {
        return None;
    }
    Some(start?..end?)
}

/// The source bytes of the selected words of one drawn text, without spaces around them.
pub(crate) fn source(src: &str, path: &str, t: &SelectedText, drawn: &str) -> Option<Range<usize>> {
    let rendered = Rendered::new(src);
    let words = t.text().trim();
    let place = |n: usize| {
        let shown = rendered.texts().nth(n)?;
        let r = unpadded(drawn, shown, &t.range())?;
        let picked = shown.get(r.clone())?;
        let start = r.start + (picked.len() - picked.trim_start().len());
        (picked.trim() == words).then(|| (n, start..start + words.len()))
    };
    let count = rendered.texts().count();
    // A place that is not in the source's own order: only the one text that reads so.
    let (n, range) = leaves::number(src, path, count).and_then(place).or_else(|| {
        let mut found = (0..count).filter_map(place);
        found.next().filter(|_| found.next().is_none())
    })?;
    let ranges = rendered.source_ranges(src, n, range);
    let (start, end) = (
        ranges.iter().map(|r| r.start).min()?,
        ranges.iter().map(|r| r.end).max()?,
    );
    (start < end).then_some(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_names_its_part_and_reads_back() {
        for kind in PartKind::ALL {
            let at = Drawn {
                block: "my-store-2".into(),
                kind,
                option: kind.of_option().then_some(3),
            };
            let path = format!("#0/doc/{}/b0/#1", at.key());
            assert_eq!(Drawn::of_path(&path), Some((at, "b0/#1")));
        }
        assert_eq!(Drawn::of_path("#0/doc/md-goal/b0"), None);
    }

    #[test]
    fn what_is_drawn_around_code_does_not_move_the_words() {
        let drawn = "a \u{2066}\u{202f}\u{202f}\u{2066}code\u{2069}\u{202f}\u{202f}\u{2069} b code";
        let shown = "a code b code";
        for (words, n) in [("a", 0), ("code", 0), ("code", 1), ("b", 0)] {
            let at = |t: &str| t.match_indices(words).nth(n).unwrap().0;
            let r = at(drawn)..at(drawn) + words.len();
            assert_eq!(unpadded(drawn, shown, &r), Some(at(shown)..at(shown) + words.len()));
        }
        assert_eq!(unpadded(drawn, "a code c code", &(0..1)), None);
        assert_eq!(unpadded(drawn, "a code b code more", &(0..1)), None);
    }
}
