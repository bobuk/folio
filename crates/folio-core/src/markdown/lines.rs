//! Lines of the source with their byte spans, and what Markdown makes of them: code
//! (where folio's extensions are plain text) and top-level headings.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag};

/// One line: `start..end` is its text without the line break, `next` is where the next
/// line starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub start: usize,
    pub end: usize,
    pub next: usize,
}

impl Line {
    pub fn text<'a>(&self, src: &'a str) -> &'a str {
        &src[self.start..self.end]
    }

    pub fn has_eol(&self) -> bool {
        self.next > self.end
    }

    pub fn blank(&self, src: &str) -> bool {
        self.text(src).trim().is_empty()
    }
}

/// The lines of `src` from byte `from`. A `\r` before `\n` belongs to the break.
pub fn split(src: &str, from: usize) -> Vec<Line> {
    let mut out = Vec::new();
    let mut at = from;
    while at < src.len() {
        let (end, next) = match src[at..].find('\n') {
            Some(i) => {
                let nl = at + i;
                let end = if nl > at && src.as_bytes()[nl - 1] == b'\r' {
                    nl - 1
                } else {
                    nl
                };
                (end, nl + 1)
            }
            None => (src.len(), src.len()),
        };
        out.push(Line { start: at, end, next });
        at = next;
    }
    out
}

/// The line break of the file: the first one it has, else `\n`.
pub fn eol(src: &str) -> &'static str {
    match src.find('\n') {
        Some(i) if i > 0 && src.as_bytes()[i - 1] == b'\r' => "\r\n",
        _ => "\n",
    }
}

/// A top-level heading: its lines and level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub range: Range<usize>,
    pub level: usize,
}

/// What Markdown sees in `src[from..]`: code and HTML ranges, top-level headings.
#[derive(Debug, Default)]
pub struct Shape {
    pub code: Vec<Range<usize>>,
    pub headings: Vec<Heading>,
}

impl Shape {
    pub fn of(src: &str, from: usize) -> Shape {
        let mut shape = Shape::default();
        let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
        let mut depth = 0usize;
        for (event, r) in Parser::new_ext(&src[from..], options).into_offset_iter() {
            let r = r.start + from..r.end + from;
            match event {
                Event::Start(tag) => {
                    match tag {
                        Tag::CodeBlock(_) | Tag::HtmlBlock => shape.code.push(r),
                        Tag::Heading { level, .. } if depth == 0 => shape.headings.push(Heading {
                            range: r,
                            level: level as usize,
                        }),
                        _ => {}
                    }
                    depth += 1;
                }
                Event::End(_) => depth = depth.saturating_sub(1),
                Event::Html(_) if depth == 0 => shape.code.push(r),
                _ => {}
            }
        }
        shape
    }

    /// The line starts inside code or HTML.
    pub fn in_code(&self, at: usize) -> bool {
        self.code.iter().any(|r| r.contains(&at))
    }
}

/// The 1-based line number of byte `at`.
pub fn line_number(lines: &[Line], at: usize) -> usize {
    lines.partition_point(|l| l.next <= at) + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_breaks_belong_to_the_break() {
        let src = "a\r\nb\nc";
        let l = split(src, 0);
        assert_eq!(l.iter().map(|l| l.text(src)).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert!(l[0].has_eol() && !l[2].has_eol());
        assert_eq!(eol(src), "\r\n");
        assert_eq!(eol("x"), "\n");
    }

    #[test]
    fn code_and_headings_are_found_with_offsets() {
        let src = "x\n## A {#a}\n\n```\nq> no\n```\n\n- ## nested\n";
        let s = Shape::of(src, 2);
        assert_eq!(s.headings.len(), 1);
        assert_eq!(&src[s.headings[0].range.clone()], "## A {#a}\n");
        let q = src.find("q>").unwrap();
        assert!(s.in_code(q));
        assert!(!s.in_code(0));
    }
}
