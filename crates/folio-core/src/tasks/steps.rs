//! The steps in the words of a block: the items of its lists, and a short title for each.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::markdown::list::dedent;

/// The longest title, in characters.
const TITLE: usize = 80;

/// An item of a list that stands in the block itself, not inside another item.
pub(super) struct Item {
    /// Where it is in the block's words, in bytes.
    pub range: Range<usize>,
    /// Its words without the marker and the box, nested lists too.
    pub text: String,
    /// `- [x]`: it is done.
    pub ticked: bool,
}

/// What the words of a block give.
pub(super) struct Steps {
    pub items: Vec<Item>,
    /// The words outside of the lists.
    pub around: String,
}

/// The items of every list of the block, in order. A nested list, a list in a quote and code are
/// words of what they stand in.
pub(super) fn steps(src: &str) -> Steps {
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let (mut depth, mut items, mut lists) = (0usize, Vec::new(), Vec::new());
    for (event, range) in Parser::new_ext(src, options).into_offset_iter() {
        match event {
            Event::Start(Tag::List(_)) if depth == 0 => {
                lists.push(range);
                depth = 1;
            }
            Event::Start(Tag::Item) if depth == 1 => {
                items.push(item(src, range));
                depth = 2;
            }
            // Whatever holds blocks: what is inside is not the block's own.
            Event::Start(Tag::List(_) | Tag::Item | Tag::BlockQuote(_)) => depth += 1,
            Event::End(TagEnd::List(_) | TagEnd::Item | TagEnd::BlockQuote(_)) => depth -= 1,
            _ => {}
        }
    }
    items.retain(|i: &Item| !i.text.is_empty());
    let (mut around, mut at) = (Vec::new(), 0);
    for l in lists.iter().chain([&(src.len()..src.len())]) {
        around.push(src[at..l.start].trim());
        at = l.end;
    }
    around.retain(|w| !w.is_empty());
    Steps {
        items,
        around: around.join("\n\n"),
    }
}

/// The item at `range`, which starts at its marker.
fn item(src: &str, range: Range<usize>) -> Item {
    let line = src[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let column = src[line..range.start].chars().count();
    let raw = &src[range.clone()];
    let marker = raw.find([' ', '\t', '\n']).unwrap_or(raw.len());
    let after = raw[marker..].len() - raw[marker..].trim_start_matches([' ', '\t']).len();
    // More than four spaces after the marker are code inside the item.
    let inside = marker + if (1..=4).contains(&after) { after } else { 1 };
    let mut lines = raw.split('\n');
    let first = lines.next().unwrap_or_default();
    let mut text = first.get(inside..).unwrap_or_default().to_owned();
    for l in lines {
        text.push('\n');
        text.push_str(&dedent(l, column + inside));
    }
    let text = text.trim();
    let boxed = |mark: &str| {
        text.strip_prefix(mark)
            .filter(|r| r.is_empty() || r.starts_with([' ', '\t', '\n']))
    };
    let ticked = boxed("[x]").or_else(|| boxed("[X]"));
    let text = ticked.or_else(|| boxed("[ ]")).unwrap_or(text).trim();
    Item {
        range,
        text: text.to_owned(),
        ticked: ticked.is_some(),
    }
}

/// A short title from the first words of a text, with no Markdown marks.
pub(super) fn title(src: &str) -> String {
    let mut words = String::new();
    for event in Parser::new_ext(src, Options::ENABLE_TASKLISTS) {
        match event {
            Event::Text(t) | Event::Code(t) => words.push_str(&t),
            Event::SoftBreak | Event::HardBreak => words.push(' '),
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::Item)
            | Event::Start(Tag::List(_))
                if !words.trim().is_empty() =>
            {
                break;
            }
            _ => {}
        }
    }
    short(&words)
}

/// `words` on one line, cut at a word when it is long.
pub(super) fn short(words: &str) -> String {
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let line = line.trim_end_matches(['.', ';', ',', ':']);
    if line.chars().count() <= TITLE {
        return line.to_owned();
    }
    let cut: String = line.chars().take(TITLE - 1).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", cut.trim_end_matches(['.', ';', ',', ':', ' ']))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn texts(src: &str) -> Vec<String> {
        steps(src).items.into_iter().map(|i| i.text).collect()
    }

    #[rstest]
    #[case("1. One.\n2. Two\n   goes on.\n", &["One.", "Two\ngoes on."])]
    #[case("- a\n  - nested\n\n  para\n- b", &["a\n- nested\n\npara", "b"])]
    #[case("- [ ] a\n- [x] b\n- [link](x)", &["a", "b", "[link](x)"])]
    #[case("Intro.\n\n- a\n\nThen:\n\n1) b", &["a", "b"])]
    #[case("> - quoted\n\n```\n- code\n```\n\nwords", &[])]
    #[case("-     indented code\n- b", &["indented code", "b"])]
    #[case("-\n- b", &["b"])]
    fn each_item_of_the_blocks_own_lists_is_a_step(#[case] src: &str, #[case] want: &[&str]) {
        assert_eq!(texts(src), want);
    }

    #[test]
    fn the_words_around_the_lists_are_kept_and_a_ticked_item_says_so() {
        let s = steps("After the release:\n\n- [x] a\n- [ ] b\n\nNot on Friday.");
        assert_eq!(s.around, "After the release:\n\nNot on Friday.");
        assert_eq!(s.items.iter().map(|i| i.ticked).collect::<Vec<_>>(), [true, false]);
    }

    #[rstest]
    #[case("Read `a.rs` **first**.\n\nMore.", "Read a.rs first")]
    #[case("Plain\n- nested", "Plain")]
    #[case("[Docs](https://x.example) then\ngo", "Docs then go")]
    fn a_title_is_the_first_words_with_no_marks(#[case] src: &str, #[case] want: &str) {
        assert_eq!(title(src), want);
    }

    #[test]
    fn a_long_title_is_cut_at_a_word() {
        let t = title(&"слово ".repeat(40));
        assert!(t.chars().count() <= TITLE && t.ends_with("слово…"), "{t}");
    }
}
