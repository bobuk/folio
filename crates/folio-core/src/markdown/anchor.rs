//! Finding a quote in a block's Markdown (CM.app's anchor fallback, decision 257): first in
//! the source as it is, then as drawn, with the markup skipped. A quote found as drawn maps
//! back to the source characters it covers. Never widens to the whole block. A thread's anchor
//! is found by [`crate::lookup`].

use crate::lookup::shown;
use crate::model::{Anchor, Block, Resolution, char_range};

fn found_in(chars: &[char], quote: &[char]) -> Vec<usize> {
    if quote.is_empty() || quote.len() > chars.len() {
        return Vec::new();
    }
    (0..=chars.len() - quote.len())
        .filter(|&i| chars[i..i + quote.len()] == *quote)
        .collect()
}

/// Finds `quote` as drawn in `src`: the source characters it covers.
fn as_drawn(src: &str, quote: &str) -> Resolution {
    let d = shown(src).chars;
    let chars: Vec<char> = d.iter().map(|x| x.0).collect();
    let q: Vec<char> = quote.chars().collect();
    match found_in(&chars, &q).as_slice() {
        [] => Resolution::Orphaned,
        [i] => {
            let (start, end) = (d[*i].1, d[i + q.len() - 1].2);
            let r = char_range(src, start..end);
            Resolution::Resolved {
                start: r.start,
                end: r.end,
            }
        }
        many => Resolution::Ambiguous { count: many.len() },
    }
}

/// Where `quote` is in the block text `src`: in the source, else as drawn.
pub fn locate(src: &str, quote: &str) -> Resolution {
    if quote.is_empty() {
        return Resolution::WholeBlock;
    }
    let chars: Vec<char> = src.chars().collect();
    let q: Vec<char> = quote.chars().collect();
    match found_in(&chars, &q).as_slice() {
        [] => as_drawn(src, quote),
        [i] => Resolution::Resolved {
            start: *i,
            end: i + q.len(),
        },
        many => Resolution::Ambiguous { count: many.len() },
    }
}

/// Where `anchor` is in the block text `text`, by the rules of [`crate::lookup`].
pub fn resolve(anchor: &Anchor, text: &str) -> Resolution {
    anchor.resolve(text)
}

/// Where `anchor` is in `block` now, in its source or as drawn: in the part of a decision it
/// was made on and in no other.
pub fn resolve_in(block: &Block, anchor: &Anchor) -> Resolution {
    block.resolve(anchor)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn quoted(src: &str, r: Resolution) -> String {
        match r {
            Resolution::Resolved { start, end } => src.chars().skip(start).take(end - start).collect(),
            other => panic!("{other:?}"),
        }
    }

    #[rstest]
    #[case("Храним **историю Доски** в daemon.", "историю", "историю")]
    #[case("Это **очень** важно", "очень важно", "очень** важно")]
    #[case("- первый пункт\n- второй пункт", "второй", "второй")]
    #[case("a `code` b", "code b", "code` b")]
    fn a_quote_is_found_in_the_source_or_as_drawn(#[case] src: &str, #[case] quote: &str, #[case] want: &str) {
        assert_eq!(quoted(src, locate(src, quote)), want);
    }

    #[test]
    fn a_missing_quote_is_orphaned_and_a_repeated_one_ambiguous() {
        assert_eq!(locate("Короткий блок", "нет такого"), Resolution::Orphaned);
        assert_eq!(locate("a b a", "a"), Resolution::Ambiguous { count: 2 });
        assert_eq!(locate("**a** b *a*", "a b"), Resolution::Resolved { start: 2, end: 7 });
    }

    #[test]
    fn an_anchor_falls_back_to_the_drawn_text() {
        let a = Anchor::capture("p1", "very important", 0, 14).unwrap();
        let text = "**very** important";
        assert_eq!(quoted(text, resolve(&a, text)), "**very** important");
    }
}
