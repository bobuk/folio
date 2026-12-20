//! Where a question anchors in a block's source (SPEC §2: positions count characters; ported
//! from CM.app's `draft/anchor.rs`). The person selects drawn Markdown; the anchor counts
//! characters of the block's Markdown text. A selection inside one drawn block maps exactly;
//! otherwise the quote is searched in the source as is, then as drawn (markup skipped); not
//! found, the question is on the whole block.

use std::ops::Range;

use folio_core::char_range;
use rune_kit::markdown::{Case, Rendered, find};

/// One span over source byte ranges, in characters.
fn span(src: &str, ranges: &[Range<usize>]) -> Option<Range<usize>> {
    let start = ranges.iter().map(|r| r.start).min()?;
    let end = ranges.iter().map(|r| r.end).max()?;
    (start < end).then(|| char_range(src, start..end))
}

/// The source characters of a selection: `selected` is the selected part of one drawn text,
/// `range` its bytes in that text, `hint` the drawn text's number when its key names it (`b1`),
/// `quote` the words to search when it does not map. `None`: the words are not in the block;
/// the question is on the whole block.
pub fn source(
    src: &str,
    hint: Option<usize>,
    selected: &str,
    range: Range<usize>,
    quote: &str,
) -> Option<Range<usize>> {
    let rendered = Rendered::new(src);
    let holds = |t: &str| !selected.is_empty() && t.get(range.clone()) == Some(selected);
    // The drawn text the key names, else the first whose bytes `range` hold the selected part.
    let block = hint
        .filter(|&i| rendered.texts().nth(i).is_some_and(holds))
        .or_else(|| rendered.texts().position(holds));
    if let Some(i) = block
        && let Some(r) = span(src, &rendered.source_ranges(src, i, range))
    {
        return Some(r);
    }
    if quote.is_empty() {
        return None;
    }
    if let Some(at) = src.find(quote) {
        return Some(char_range(src, at..at + quote.len()));
    }
    find(src, quote, Case::Sensitive).first().and_then(|m| span(src, m))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(src: &str, r: Option<Range<usize>>) -> String {
        let r = r.expect("not found");
        src.chars().skip(r.start).take(r.end - r.start).collect()
    }

    #[test]
    fn a_word_inside_bold_maps_to_its_source_characters() {
        let src = "Храним **историю Доски** в daemon.";
        let drawn = "Храним историю Доски в daemon.";
        let at = drawn.find("историю").unwrap();
        let r = source(src, None, "историю", at..at + "историю".len(), "историю");
        assert_eq!(picked(src, r), "историю");
    }

    #[test]
    fn a_word_in_a_second_paragraph_maps_into_it_by_its_key() {
        let src = "Первый абзац.\n\nВторой `абзац` тут.";
        let drawn = "Второй абзац тут.";
        let at = drawn.find("абзац").unwrap();
        let r = source(src, Some(1), "абзац", at..at + "абзац".len(), "абзац");
        assert_eq!(r, Some(23..28));
        assert_eq!(picked(src, r), "абзац");
    }

    #[test]
    fn a_selection_across_list_items_is_found_by_its_quote() {
        let src = "- первый пункт\n- второй пункт";
        let r = source(src, None, "не тот текст", 0..4, "второй");
        assert_eq!(picked(src, r), "второй");
    }

    #[test]
    fn a_quote_with_markup_inside_is_found_as_drawn() {
        let src = "Это **очень** важно";
        let r = source(src, None, "", 0..0, "очень важно");
        assert_eq!(picked(src, r), "очень** важно");
    }

    #[test]
    fn a_quote_that_is_not_there_is_the_whole_block() {
        assert_eq!(source("Короткий блок", None, "", 0..0, "нет такого"), None);
    }
}
