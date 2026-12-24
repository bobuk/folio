//! A block's Markdown in pieces, so that something can stand between two of its paragraphs. A
//! piece holds whole top-level parts (a paragraph, a heading, a list, a table, code), so a list
//! goes on counting and a table stays one. The key of a piece says which bytes of the block it is:
//! a selection in it maps back to the block's source.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag};
use rune_kit::markdown::Highlight;

use crate::blocks::WORDS;
use crate::search::Marks;

const PIECE: &str = "at-";

pub(crate) struct Piece {
    /// Its bytes in the block's source.
    pub range: Range<usize>,
    /// What is drawn: those bytes, and after them the targets its links name.
    pub src: String,
    /// The things that stand after it, by their number.
    pub after: Vec<usize>,
}

impl Piece {
    /// What of the bytes `r` of the whole text is in this piece, by its own bytes.
    pub fn inside(&self, r: &Range<usize>) -> Option<Range<usize>> {
        let (start, end) = (r.start.max(self.range.start), r.end.min(self.range.end));
        (start < end).then(|| start - self.range.start..end - self.range.start)
    }

    /// The highlights of the whole text that are in this piece, by its own bytes.
    pub fn marks(&self, all: &Marks) -> Marks {
        let one = |(ranges, mark): &(Vec<Range<usize>>, Highlight)| {
            let mine: Vec<_> = ranges.iter().filter_map(|r| self.inside(r)).collect();
            (!mine.is_empty()).then(|| (mine, mark.clone()))
        };
        all.iter().filter_map(one).collect()
    }
}

/// The key of the piece `range` of a block's words; no other element of the page has it.
pub(crate) fn key(block: &str, range: &Range<usize>) -> String {
    format!("{PIECE}{}-{}-{block}", range.start, range.end)
}

/// The bytes a key of a piece names.
fn of_key(key: &str) -> Option<Range<usize>> {
    let mut parts = key.strip_prefix(PIECE)?.splitn(3, '-');
    let (start, end, _) = (parts.next()?, parts.next()?, parts.next()?);
    Some(start.parse().ok()?..end.parse().ok()?)
}

/// `src` cut after the paragraph each of `ends` is in (the byte where a quote ends), in order.
pub(crate) fn split(src: &str, ends: &[usize]) -> Vec<Piece> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let parser = Parser::new_ext(src, options);
    let mut targets: Vec<Range<usize>> = parser
        .reference_definitions()
        .iter()
        .map(|(_, d)| d.span.clone())
        .collect();
    targets.sort_by_key(|r| r.start);
    let (mut parts, mut depth, mut raw): (Vec<usize>, usize, bool) = (Vec::new(), 0, false);
    for (event, r) in parser.into_offset_iter() {
        let top = depth == 0;
        match event {
            Event::Start(tag) => {
                if top {
                    raw = matches!(tag, Tag::CodeBlock(_) | Tag::HtmlBlock);
                }
                depth += 1;
            }
            Event::End(_) => {
                depth -= 1;
                continue;
            }
            _ => {}
        }
        if top {
            // From the start of its line: a part's own bytes begin after its indent.
            parts.push(src[..r.start].rfind('\n').map_or(0, |i| i + 1));
        }
    }
    let part = |end: usize| parts.iter().rposition(|&s| s < end.max(1)).unwrap_or(0);
    let mut out: Vec<Piece> = Vec::new();
    let mut start = 0;
    let mut cuts: Vec<(usize, usize)> = ends.iter().enumerate().map(|(n, &e)| (part(e), n)).collect();
    cuts.sort();
    for (at, n) in cuts {
        let end = parts.get(at + 1).copied().unwrap_or(src.len());
        match out.last_mut() {
            Some(last) if last.range.end == end => last.after.push(n),
            _ => {
                out.push(Piece {
                    range: start..end,
                    src: String::new(),
                    after: vec![n],
                });
                start = end;
            }
        }
    }
    if start < src.len() || out.is_empty() {
        out.push(Piece {
            range: start..src.len(),
            src: String::new(),
            after: Vec::new(),
        });
    }
    for p in &mut out {
        p.src = src[p.range.clone()].to_owned();
        // Code or HTML that nothing closes would draw the targets as its own words.
        if p.range.end == src.len() && raw {
            continue;
        }
        let away = targets
            .iter()
            .filter(|t| t.start < p.range.start || t.start >= p.range.end);
        for (i, t) in away.enumerate() {
            p.src.push_str(if i == 0 { "\n\n" } else { "\n" });
            p.src.push_str(src[t.clone()].trim_end());
        }
    }
    out
}

/// Where a drawn text of a block's words is, by its path `md-<block>[/at-<bytes>-<block>]/b0/…`: the
/// block, its piece, and the rest of the path.
pub(crate) fn of_path(path: &str) -> Option<(&str, Option<Range<usize>>, &str)> {
    let mut at = 0;
    let (block, rest) = path.split('/').find_map(|part| {
        at += part.len() + 1;
        Some((part.strip_prefix(WORDS)?, path.get(at..).unwrap_or("")))
    })?;
    // The keys of a column between them have no name.
    let mut rest_at = rest;
    while let Some((head, tail)) = rest_at.split_once('/') {
        if let Some(range) = of_key(head) {
            return Some((block, Some(range), tail));
        }
        if !head.starts_with('#') {
            break;
        }
        rest_at = tail;
    }
    Some((block, None, rest))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;

    fn cut(src: &str, after: &[&str]) -> Vec<(String, Vec<usize>)> {
        let ends: Vec<usize> = after.iter().map(|w| src.find(w).unwrap() + w.len()).collect();
        let pieces = split(src, &ends);
        pieces
            .iter()
            .map(|p| (src[p.range.clone()].to_owned(), p.after.clone()))
            .collect()
    }

    #[rstest]
    #[case("one\n\ntwo\n\nthree", &["two"], &["one\n\ntwo\n\n", "three"])]
    #[case("one\n\ntwo", &["two"], &["one\n\ntwo"])]
    #[case("# head\none\n- a\n- b\n\nend", &["- a"], &["# head\none\n- a\n- b\n\n", "end"])]
    #[case("1. a\n\n   more\n2. b\n\n| x |\n|---|\n| y |\n\nend", &["more", "y"],
           &["1. a\n\n   more\n2. b\n\n", "| x |\n|---|\n| y |\n\n", "end"])]
    #[case("one\n\n    code\n\nend", &["one"], &["one\n\n", "    code\n\nend"])]
    fn a_cut_is_after_the_whole_paragraph_list_or_table(
        #[case] src: &str,
        #[case] after: &[&str],
        #[case] want: &[&str],
    ) {
        let got: Vec<String> = cut(src, after).into_iter().map(|(t, _)| t).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn two_quotes_of_one_paragraph_have_one_cut() {
        let got = cut("a b\n\nc", &["a", "b"]);
        assert_eq!(got, [("a b\n\n".to_owned(), vec![0, 1]), ("c".to_owned(), vec![])]);
    }

    #[test]
    fn a_link_finds_its_target_from_another_piece() {
        let src = "See [the rules][r].\n\nNext.\n\n[r]: https://example.com/rules";
        let pieces = split(src, &["See".len()]);
        assert!(
            pieces[0].src.ends_with("[r]: https://example.com/rules"),
            "{}",
            pieces[0].src
        );
        let open = "[r]: https://example.com\n\nSee [it][r].\n\n```\ncode";
        assert!(split(open, &[30]).last().unwrap().src.ends_with("```\ncode"));
    }

    #[test]
    fn a_path_names_the_block_and_the_piece() {
        assert_eq!(of_path("#0/doc/md-my-goal/b0/#1"), Some(("my-goal", None, "b0/#1")));
        let path = format!("doc/md-my-goal/{}/b0", key("my-goal", &(5..20)));
        assert_eq!(of_path(&path), Some(("my-goal", Some(5..20), "b0")));
        assert_eq!(of_path("doc/part-question-x-goal/b0"), None);
    }

    proptest! {
        #[test]
        fn the_pieces_are_the_whole_text(src in "[ab #>|`\n-]{0,40}", ends in prop::collection::vec(0usize..40, 0..4)) {
            let pieces = split(&src, &ends);
            let all: String = pieces.iter().map(|p| &src[p.range.clone()]).collect();
            prop_assert_eq!(all, src);
            prop_assert_eq!(pieces.iter().map(|p| p.after.len()).sum::<usize>(), ends.len());
        }
    }
}
