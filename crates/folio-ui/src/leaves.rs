//! Which text of drawn Markdown a selected one is. Rune names every drawn text by its place
//! (`b1/i0/b0`: the first text of the first item of the second block), and gives the texts of
//! a source only in their order; here is the place of each one, so that a word standing in two
//! items or two cells is taken where the person picked it.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// Something that holds blocks (the text itself, a quote, an item), a list or a table.
struct Inside {
    path: Vec<String>,
    next: usize,
    /// Words of a tight item with no paragraph of their own are being read.
    words: bool,
    holds: Holds,
}

#[derive(PartialEq)]
enum Holds {
    Blocks,
    Items,
    Rows,
    Cells,
}

impl Inside {
    fn new(path: Vec<String>, holds: Holds) -> Inside {
        Inside {
            path,
            next: 0,
            words: false,
            holds,
        }
    }

    /// The path of the next thing inside, named `mark` and its number.
    fn child(&mut self, mark: &str) -> Vec<String> {
        let mut path = self.path.clone();
        path.push(format!("{mark}{}", self.next));
        self.next += 1;
        self.words = false;
        path
    }
}

/// The places of the texts `src` draws, in their order.
fn places(src: &str) -> Vec<Vec<String>> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let mut out = Vec::new();
    let mut stack = vec![Inside::new(Vec::new(), Holds::Blocks)];
    let mut leaf = false;
    for event in Parser::new_ext(src, options) {
        let Some(top) = stack.last_mut() else { break };
        match event {
            Event::Start(Tag::Paragraph | Tag::Heading { .. } | Tag::CodeBlock(_) | Tag::HtmlBlock) => {
                out.push(top.child("b"));
                leaf = true;
            }
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::HtmlBlock) => leaf = false,
            Event::Start(Tag::BlockQuote(_)) => {
                let path = top.child("b");
                stack.push(Inside::new(path, Holds::Blocks));
            }
            Event::Start(Tag::List(_)) => {
                let path = top.child("b");
                stack.push(Inside::new(path, Holds::Items));
            }
            Event::Start(Tag::Item) => {
                let path = top.child("i");
                stack.push(Inside::new(path, Holds::Blocks));
            }
            Event::Start(Tag::Table(_)) => {
                let path = top.child("b");
                stack.push(Inside::new(path, Holds::Rows));
            }
            Event::Start(Tag::TableHead) => {
                let mut path = top.path.clone();
                path.push("th".into());
                stack.push(Inside::new(path, Holds::Cells));
            }
            Event::Start(Tag::TableRow) => {
                let path = top.child("r");
                stack.push(Inside::new(path, Holds::Cells));
            }
            Event::Start(Tag::TableCell) => out.push(top.child("c")),
            Event::End(
                TagEnd::BlockQuote(_)
                | TagEnd::List(_)
                | TagEnd::Item
                | TagEnd::Table
                | TagEnd::TableHead
                | TagEnd::TableRow,
            ) => {
                stack.pop();
            }
            Event::Rule => {
                top.child("b");
            }
            // Words right in an item: its text with no paragraph.
            _ if !leaf && !top.words && top.holds == Holds::Blocks && stack.len() > 1 => {
                if let Event::Text(_) | Event::Code(_) | Event::Start(_) | Event::InlineHtml(_) = event
                    && let Some(top) = stack.last_mut()
                {
                    out.push(top.child("b"));
                    top.words = true;
                }
            }
            _ => {}
        }
    }
    out
}

/// A part of a drawn text's path that names its place.
fn names(part: &str) -> bool {
    let numbered = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    part == "th" || part.strip_prefix(['b', 'i', 'r', 'c']).is_some_and(numbered)
}

/// The number of the drawn text at `path` (its part under the Markdown's own key) among the
/// `count` texts `src` draws; `None` when the places do not add up.
pub fn number(src: &str, path: &str, count: usize) -> Option<usize> {
    let all = places(src);
    if all.len() != count {
        return None;
    }
    let at: Vec<&str> = path.split('/').filter(|p| names(p)).collect();
    // Long code is drawn in pieces, with parts of their own after its place.
    all.iter()
        .position(|p| p.len() <= at.len() && p.iter().zip(&at).all(|(a, b)| a == b))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use rune_kit::markdown::Rendered;

    use super::*;

    const SRC: &str = "Intro same\n\n- same\n- two\n  - same\n\n  para same\n\n| a | b |\n|---|---|\n| same | x |\n| y | same |\n\n```\ncode same\nline\n```\n\n---\n\n> quote same\n\n1. `same`\n2. **z**";

    #[rstest]
    #[case("b0", 0, "Intro same")]
    #[case("b1/i0/#1/b0", 1, "same")]
    #[case("b1/i1/#1/b1/i0/#1/b0", 3, "same")]
    #[case("b1/i1/#1/b2", 4, "para same")]
    #[case("b2/#0/th/c1/#0", 6, "b")]
    #[case("b2/#0/r0/c0/#0", 7, "same")]
    #[case("b2/#0/r1/c1/#0", 10, "same")]
    #[case("b3/scroll/#0/#0", 11, "code same\nline")]
    #[case("b5/#1/b0", 12, "quote same")]
    #[case("b6/i0/#1/b0", 13, "same")]
    fn a_drawn_text_is_found_by_its_place(#[case] path: &str, #[case] n: usize, #[case] words: &str) {
        let rendered = Rendered::new(SRC);
        assert_eq!(number(SRC, path, rendered.texts().count()), Some(n));
        assert_eq!(rendered.texts().nth(n), Some(words));
    }
}
