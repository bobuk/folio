//! The lookup before this one, kept to compare with: exact words in the block, the offsets of
//! the anchor on a tie, then the exact words as drawn. Not to be changed.

use folio_core::{Anchor, Block, CONTEXT_CHARS, Resolution, char_range};
use pulldown_cmark::{Event, Options, Parser, TagEnd};

struct Place {
    start: usize,
    before: usize,
    after: usize,
    whole_before: bool,
    whole_after: bool,
}

fn places(a: &Anchor, text: &str) -> Vec<Place> {
    let chars: Vec<char> = text.chars().collect();
    let quote: Vec<char> = a.quote.chars().collect();
    let prefix: Vec<char> = a.prefix.chars().collect();
    let suffix: Vec<char> = a.suffix.chars().collect();
    if quote.is_empty() {
        return Vec::new();
    }
    let agree = |a: &mut dyn Iterator<Item = (&char, &char)>| a.take_while(|(a, b)| a == b).count();
    let from_start = prefix.len() < CONTEXT_CHARS && a.start == prefix.len();
    (0..chars.len().saturating_sub(quote.len()) + 1)
        .filter(|&i| chars.get(i..i + quote.len()) == Some(&quote[..]))
        .map(|start| {
            let end = start + quote.len();
            let before = agree(&mut chars[..start].iter().rev().zip(prefix.iter().rev()));
            let after = agree(&mut chars[end..].iter().zip(&suffix));
            Place {
                start,
                before,
                after,
                whole_before: before == prefix.len() && (!from_start || start == before),
                whole_after: after == suffix.len() && (suffix.len() >= CONTEXT_CHARS || end + after == chars.len()),
            }
        })
        .collect()
}

fn at(a: &Anchor, start: usize) -> Resolution {
    Resolution::Resolved {
        start,
        end: start + a.quote.chars().count(),
    }
}

fn known(a: &Anchor, places: &[Place]) -> Option<Resolution> {
    if a.prefix.is_empty() && a.suffix.is_empty() {
        return None;
    }
    let one = |keep: &dyn Fn(&&Place) -> bool| {
        let mut found = places.iter().filter(|p| keep(p));
        (found.next().map(|p| p.start), found.count())
    };
    match one(&|p| p.whole_before && p.whole_after) {
        (Some(start), 0) => Some(at(a, start)),
        (Some(_), _) => None,
        (None, _) => match one(&|p| p.whole_before || p.whole_after) {
            (Some(start), 0) => Some(at(a, start)),
            _ => None,
        },
    }
}

fn resolve_part(a: &Anchor, text: &str) -> Resolution {
    let places = places(a, text);
    if let [] | [_] = places.as_slice() {
        return places.first().map_or(Resolution::Orphaned, |p| at(a, p.start));
    }
    let exact = |p: &&Place| p.whole_before && p.whole_after;
    let no_context = a.prefix.is_empty() && a.suffix.is_empty();
    if places.iter().filter(exact).any(|p| p.start == a.start) && !no_context {
        return at(a, a.start);
    }
    known(a, &places).unwrap_or(Resolution::Ambiguous { count: places.len() })
}

fn resolve_text(a: &Anchor, text: &str) -> Resolution {
    if a.is_whole_block() {
        return Resolution::WholeBlock;
    }
    if a.part.is_some() {
        return resolve_part(a, text);
    }
    let places = places(a, text);
    let score = |p: &Place| p.before + p.after;
    let best = places.iter().map(score).max().unwrap_or(0);
    let best: Vec<usize> = places.iter().filter(|p| score(p) == best).map(|p| p.start).collect();
    match best.as_slice() {
        [] => Resolution::Orphaned,
        [one] => at(a, *one),
        many if many.contains(&a.start) => at(a, a.start),
        many => Resolution::Ambiguous { count: many.len() },
    }
}

fn drawn(src: &str) -> Vec<(char, usize, usize)> {
    let mut out = Vec::new();
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    for (event, r) in Parser::new_ext(src, options).into_offset_iter() {
        match event {
            Event::Text(t) | Event::Code(t) => {
                if let Some(at) = src[r.clone()].find(&*t) {
                    let base = r.start + at;
                    out.extend(t.char_indices().map(|(i, c)| (c, base + i, base + i + c.len_utf8())));
                } else {
                    out.extend(t.chars().map(|c| (c, r.start, r.end)));
                }
            }
            Event::SoftBreak => out.push((' ', r.start, r.end)),
            Event::HardBreak => out.push(('\n', r.start, r.end)),
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::CodeBlock) => {
                out.push(('\n', r.end, r.end));
            }
            _ => {}
        }
    }
    out
}

fn as_drawn(src: &str, quote: &str) -> Resolution {
    let d = drawn(src);
    let chars: Vec<char> = d.iter().map(|x| x.0).collect();
    let q: Vec<char> = quote.chars().collect();
    if q.is_empty() || q.len() > chars.len() {
        return Resolution::Orphaned;
    }
    let found: Vec<usize> = (0..=chars.len() - q.len())
        .filter(|&i| chars[i..i + q.len()] == q[..])
        .collect();
    match found.as_slice() {
        [] => Resolution::Orphaned,
        [i] => {
            let r = char_range(src, d[*i].1..d[i + q.len() - 1].2);
            Resolution::Resolved {
                start: r.start,
                end: r.end,
            }
        }
        many => Resolution::Ambiguous { count: many.len() },
    }
}

/// Where the old lookup found `a`: only in its own block or part.
pub fn resolve_in(b: &Block, a: &Anchor) -> Resolution {
    let Some(text) = b.anchored_text(a) else {
        return Resolution::Orphaned;
    };
    match resolve_text(a, &text) {
        Resolution::Orphaned => as_drawn(&text, &a.quote),
        r => r,
    }
}
