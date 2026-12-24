//! Which text of drawn Markdown a selected one is. Rune names every drawn text by its place
//! (`b1/i0/b0`: the first text of the first item of the second block), and gives the texts of
//! a source only in their order; here is the place of each one, so that a word standing in two
//! items or two cells is taken where the person picked it. The same reading gives the bytes of
//! the code and of the images, for a question about a whole one.

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// Something that holds blocks (the text itself, a quote, an item), a list or a table.
struct Inside {
    path: Vec<String>,
    next: usize,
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
        Inside { path, next: 0, holds }
    }

    /// The path of the next thing inside, named `mark` and its number.
    fn child(&mut self, mark: &str) -> Vec<String> {
        let mut path = self.path.clone();
        path.push(format!("{mark}{}", self.next));
        self.next += 1;
        path
    }
}

/// A fenced or indented block of code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fence {
    /// The bytes of the whole block with its fences, without the line end after it.
    pub range: Range<usize>,
    pub lang: String,
    /// The code as it is drawn: every line ends with `\n`, the last one with nothing.
    pub code: String,
    /// The code with the line ends of the source.
    pub exact: String,
}

/// An image Rune draws as a block of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// The bytes of the whole reference: `![alt](address)`.
    pub range: Range<usize>,
    pub address: String,
    pub alt: String,
}

/// What a source draws, in its order.
#[derive(Default)]
pub struct Drawn {
    /// The places of its texts.
    places: Vec<Vec<String>>,
    /// Its code, as Rune counts it for a frame (a `diff` has a count of its own).
    pub fences: Vec<Fence>,
    pub pictures: Vec<Picture>,
}

/// A paragraph being read. An image in it, unless in a link or emphasis, ends it: the words before
/// are one text, the image is a block, the words after it begin another.
#[derive(Default)]
struct Para {
    words: bool,
    /// Links, emphasis and images that are not blocks of their own, open now.
    styles: usize,
}

/// The first word of a fence's info line is the language of a diff, which is drawn by lines.
fn is_diff(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("diff") || lang.eq_ignore_ascii_case("patch")
}

/// The range without the line ends after its last word.
fn trimmed(src: &str, r: Range<usize>) -> Range<usize> {
    r.start..r.start + src[r].trim_end_matches(['\n', '\r', ' ', '\t', '>']).len()
}

pub fn drawn(src: &str) -> Drawn {
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let mut out = Drawn::default();
    let mut stack = vec![Inside::new(Vec::new(), Holds::Blocks)];
    let mut para: Option<Para> = None;
    let mut fence: Option<Fence> = None;
    let mut picture: Option<Picture> = None;
    // Inside a heading, an HTML block or a cell: one text, whatever is in it.
    let mut whole = false;
    for (event, at) in Parser::new_ext(src, options).into_offset_iter() {
        if let Some(p) = &mut picture {
            match event {
                Event::Text(t) | Event::Code(t) => p.alt.push_str(&t),
                Event::SoftBreak | Event::HardBreak => p.alt.push(' '),
                Event::End(TagEnd::Image) => {
                    if let (Some(top), Some(p)) = (stack.last_mut(), picture.take()) {
                        let path = top.child("b");
                        if !p.alt.is_empty() {
                            out.places.push(path);
                        }
                        out.pictures.push(p);
                    }
                }
                _ => {}
            }
            continue;
        }
        if let Some(f) = &mut fence {
            match event {
                Event::Text(t) => {
                    // The reader leaves the `\r` of a line end out.
                    if t.starts_with('\n') && src[..at.start].ends_with('\r') {
                        f.exact.push('\r');
                    }
                    f.exact.push_str(&t);
                    f.code.push_str(&t);
                }
                Event::End(TagEnd::CodeBlock) => {
                    let done = fence.take().filter(|f| !is_diff(&f.lang));
                    out.fences.extend(done.map(|mut f| {
                        f.code
                            .truncate(f.code.strip_suffix('\n').map_or(f.code.len(), str::len));
                        let end = f.exact.strip_suffix('\n').unwrap_or(&f.exact);
                        f.exact.truncate(end.strip_suffix('\r').unwrap_or(end).len());
                        f
                    }));
                }
                _ => {}
            }
            continue;
        }
        if whole {
            whole = !matches!(
                event,
                Event::End(TagEnd::Heading(_) | TagEnd::HtmlBlock | TagEnd::TableCell)
            );
            continue;
        }
        let Some(top) = stack.last_mut() else { break };
        // Words right in an item have no paragraph of their own.
        let inline = matches!(
            event,
            Event::Text(_)
                | Event::Code(_)
                | Event::InlineHtml(_)
                | Event::SoftBreak
                | Event::HardBreak
                | Event::Start(Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. })
                | Event::End(TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image)
        );
        if inline && top.holds == Holds::Blocks {
            let p = para.get_or_insert_default();
            match event {
                Event::Text(t) => p.words |= !t.trim().is_empty(),
                Event::Code(_) => p.words = true,
                Event::Start(Tag::Image { dest_url, .. }) if p.styles == 0 && !dest_url.is_empty() => {
                    if std::mem::take(&mut p.words) {
                        out.places.push(top.child("b"));
                    }
                    picture = Some(Picture {
                        range: at,
                        address: dest_url.into_string(),
                        alt: String::new(),
                    });
                }
                Event::Start(_) => p.styles += 1,
                Event::End(_) => p.styles = p.styles.saturating_sub(1),
                _ => {}
            }
            continue;
        }
        // Any other event ends the words before it.
        if !matches!(event, Event::TaskListMarker(_)) && para.take().is_some_and(|p| p.words) {
            out.places.push(top.child("b"));
        }
        match event {
            Event::Start(Tag::Heading { .. } | Tag::HtmlBlock) => {
                out.places.push(top.child("b"));
                whole = true;
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                out.places.push(top.child("b"));
                let info = match &kind {
                    CodeBlockKind::Fenced(info) => info.as_ref(),
                    CodeBlockKind::Indented => "",
                };
                fence = Some(Fence {
                    range: trimmed(src, at),
                    lang: info.split_whitespace().next().unwrap_or("").to_owned(),
                    code: String::new(),
                    exact: String::new(),
                });
            }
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
            Event::Start(Tag::TableCell) => {
                out.places.push(top.child("c"));
                whole = true;
            }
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
    let all = drawn(src).places;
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

    #[test]
    fn an_image_in_a_paragraph_is_a_block_between_its_words() {
        let src =
            "before ![same](a.png) after\n\n![](b.png)\n\n**![bold](c.png)** x\n\n- ![same](d.png)\n- same\n\nend";
        let rendered = Rendered::new(src);
        let texts: Vec<_> = rendered.texts().map(str::trim).collect();
        assert_eq!(texts, ["before", "same", "after", "bold x", "same", "same", "end"]);
        let n = |path: &str| number(src, path, texts.len());
        assert_eq!([n("b0"), n("b1"), n("b2")], [Some(0), Some(1), Some(2)]);
        assert_eq!([n("b4"), n("b5/i0/b0"), n("b5/i1/b0"), n("b6")], [3, 4, 5, 6].map(Some));
        let d = drawn(src);
        let refs: Vec<_> = d.pictures.iter().map(|p| &src[p.range.clone()]).collect();
        assert_eq!(refs, ["![same](a.png)", "![](b.png)", "![same](d.png)"]);
        assert_eq!(d.pictures[2].address, "d.png");
    }

    #[rstest]
    #[case::in_a_link("[![badge](a.png)](url) ![pic](b.png) after")]
    #[case::in_emphasis("**![icon](a.png)** ![pic](b.png) after")]
    #[case::with_no_address("![empty]() ![pic](b.png) after")]
    fn an_image_after_one_that_is_not_a_block_is_a_block(#[case] src: &str) {
        let d = drawn(src);
        let refs: Vec<_> = d.pictures.iter().map(|p| &src[p.range.clone()]).collect();
        assert_eq!(refs, ["![pic](b.png)"]);
        assert_eq!(d.pictures[0].address, "b.png");
        let rendered = Rendered::new(src);
        let texts: Vec<_> = rendered.texts().map(str::trim).collect();
        assert_eq!(d.places.len(), texts.len());
        // The words before the picture, its own, and the words after it.
        assert_eq!(number(src, "b2", texts.len()), Some(2));
        assert_eq!(texts[1..], ["pic", "after"]);
    }

    #[test]
    fn a_fence_is_known_with_its_marks_also_in_a_list() {
        let src = "```rust\nlet a;\n```\n\n- item\n\n  ~~~\n  плюс\n    two\n  ~~~\n\n```diff\n+a\n```\n\n    indented\n\n```mermaid\ngraph TD\n```";
        let f = drawn(src).fences;
        let whole: Vec<_> = f.iter().map(|f| &src[f.range.clone()]).collect();
        assert_eq!(whole[0], "```rust\nlet a;\n```");
        assert_eq!(whole[1], "~~~\n  плюс\n    two\n  ~~~");
        assert_eq!(whole[3], "```mermaid\ngraph TD\n```");
        let code: Vec<_> = f.iter().map(|f| (f.lang.as_str(), f.code.as_str())).collect();
        assert_eq!(
            code,
            [
                ("rust", "let a;"),
                ("", "плюс\n  two"),
                ("", "indented"),
                ("mermaid", "graph TD")
            ]
        );
    }

    proptest::proptest! {
        /// Every mix of the things a block may have draws as many texts as it has places, so a
        /// selected text is always found by its place.
        #[test]
        fn each_drawn_text_has_a_place(parts in proptest::collection::vec(0usize..17, 1..7)) {
            const PARTS: [&str; 17] = [
                "word", "word ![pic](a.png) word", "![pic](a.png)", "![](a.png)", "a [![x](b.png)](c) d",
                "- one\n- ![pic](a.png) two\n- three\n\n  four", "```rust\nfn a() {}\n```", "> quote\n>\n> ![pic](q.png)",
                "| a | ![c](d.png) |\n|---|---|\n| word | x |", "# head ![pic](a.png)", "---", "1. **bold**\n   - `code`",
                "a\\\n![pic](a.png)\nb", "- [ ] task\n- [x] ![pic](a.png)",
                "[![x](b.png)](c) ![pic](a.png) d", "**![x](b.png)** ![pic](a.png) d", "![x]() ![pic](a.png) d",
            ];
            let src = parts.iter().map(|&i| PARTS[i]).collect::<Vec<_>>().join("\n\n");
            proptest::prop_assert_eq!(drawn(&src).places.len(), Rendered::new(&src).texts().count(), "{}", src);
        }
    }

    #[test]
    fn code_keeps_its_line_ends_and_loses_only_its_fences() {
        let exact = |src: &str| drawn(src).fences.into_iter().map(|f| f.exact).collect::<Vec<_>>();
        assert_eq!(
            exact("```rust\r\n  \u{430}\r\n\r\n\tb\r\n```\r\n"),
            ["  \u{430}\r\n\r\n\tb"]
        );
        assert_eq!(exact("```\n a\r\nb\n\n```"), [" a\r\nb\n"]);
        assert_eq!(exact("- x\r\n  ```\r\n    a\r\n  b\r\n  ```"), ["  a\r\nb"]);
        assert_eq!(drawn("```\r\na\r\nb\r\n```").fences[0].code, "a\nb");
    }
}
