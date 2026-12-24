//! A Markdown text as it is drawn, each character with the source bytes it came from, and the
//! words of it.

use std::ops::Range;

/// The end of a paragraph, a heading, an item or a cell of a table in a drawn text.
pub(super) const BREAK: char = '\n';

/// One drawn character and the source bytes it covers.
pub(crate) type Drawn = (char, usize, usize);

/// A drawn text and the pieces of it that stand in markup.
#[derive(Debug, Default)]
pub(crate) struct Shown {
    pub chars: Vec<Drawn>,
    /// Bold, code, links and the like: the drawn characters inside, and the source bytes of the
    /// whole with its marks.
    marks: Vec<(Range<usize>, Range<usize>)>,
}

/// The drawn text of `src`.
#[cfg(feature = "markdown")]
pub(crate) fn shown(src: &str) -> Shown {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let mut out = Shown::default();
    let mut open = Vec::new();
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    for (event, r) in Parser::new_ext(src, options).into_offset_iter() {
        let from = out.chars.len();
        match event {
            Event::Text(ref t) | Event::Code(ref t) => {
                if let Some(at) = src[r.clone()].find(&**t) {
                    let base = r.start + at;
                    let chars = t.char_indices().map(|(i, c)| (c, base + i, base + i + c.len_utf8()));
                    out.chars.extend(chars);
                } else {
                    out.chars.extend(t.chars().map(|c| (c, r.start, r.end)));
                }
                if matches!(event, Event::Code(_)) {
                    out.marks.push((from..out.chars.len(), r));
                }
            }
            Event::SoftBreak | Event::HardBreak => out.chars.push((' ', r.start, r.end)),
            Event::Start(Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Link { .. }) => open.push(from),
            Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link) => {
                let start = open.pop().unwrap_or(from);
                out.marks.push((start..from, r));
            }
            Event::End(
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::CodeBlock | TagEnd::TableCell,
            ) => out.chars.push((BREAK, r.end, r.end)),
            _ => {}
        }
    }
    out
}

/// With no Markdown in the crate a text is drawn as it is.
#[cfg(not(feature = "markdown"))]
pub(crate) fn shown(src: &str) -> Shown {
    let blank = |i: usize| src[i..].trim_start_matches([' ', '\t', '\r']).starts_with('\n');
    let chars = src.char_indices().map(|(i, c)| match c {
        '\n' if blank(i + 1) => (BREAK, i, i + 1),
        '\n' => (' ', i, i + 1),
        c => (c, i, i + c.len_utf8()),
    });
    Shown {
        chars: chars.collect(),
        marks: Vec::new(),
    }
}

impl Shown {
    /// The source bytes of drawn characters `span`, which has at least one. Markup that stands
    /// whole in the span goes with it, so the words can be replaced and no mark is left alone.
    pub fn source(&self, span: &Range<usize>) -> Range<usize> {
        let (mut start, mut end) = (self.chars[span.start].1, self.chars[span.end - 1].2);
        for (inside, whole) in &self.marks {
            if !inside.is_empty() && span.start <= inside.start && inside.end <= span.end {
                start = start.min(whole.start);
                end = end.max(whole.end);
            }
        }
        start..end
    }
}

/// The drawn text of `src` in one line, for a person to read.
pub fn plain(src: &str) -> String {
    let text: String = shown(src).chars.into_iter().map(|d| d.0).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Word,
    /// One character that is no letter.
    Sign,
    /// The end of a paragraph, or an edge of the text.
    Break,
}

/// A word of a drawn text.
#[derive(Clone, Debug)]
pub(super) struct Token {
    pub kind: Kind,
    pub text: String,
    lower: String,
    /// Its letters: how much it counts.
    pub weight: usize,
    /// Its characters in the drawn text.
    pub at: Range<usize>,
}

/// How much an edge of a paragraph counts, in letters.
const BREAK_WEIGHT: usize = 4;

impl Token {
    fn new(kind: Kind, text: String, at: Range<usize>) -> Token {
        let weight = match kind {
            Kind::Word => text.chars().count(),
            Kind::Sign => 1,
            Kind::Break => BREAK_WEIGHT,
        };
        Token {
            kind,
            lower: text.to_lowercase(),
            text,
            weight,
            at,
        }
    }

    pub fn edge(at: usize) -> Token {
        Token::new(Kind::Break, String::new(), at..at)
    }

    /// How many of its letters `other` agrees with: all for the same word, three quarters for
    /// the same word in another case or form (the first two thirds, at least four letters).
    pub fn agrees(&self, other: &Token) -> usize {
        if self.kind != other.kind {
            return 0;
        }
        if self.text == other.text {
            return self.weight;
        }
        if self.kind != Kind::Word {
            return 0;
        }
        let longest = self.lower.chars().count().max(other.lower.chars().count());
        let number = |t: &str| t.chars().any(|c| c.is_ascii_digit());
        let first = self
            .lower
            .chars()
            .zip(other.lower.chars())
            .take_while(|(x, y)| x == y)
            .count();
        let form = first >= 4 && first * 3 >= longest * 2 && !number(&self.lower);
        if self.lower == other.lower || form {
            (self.weight * 3 / 4).max(1)
        } else {
            0
        }
    }

    /// `self` is a word cut by the limit of a context: the end (`tail`) or the start of `other`.
    pub fn cut_of(&self, other: &Token, tail: bool) -> bool {
        self.kind == Kind::Word
            && other.kind == Kind::Word
            && if tail {
                other.text.ends_with(&self.text)
            } else {
                other.text.starts_with(&self.text)
            }
    }
}

/// A character that belongs to the word before it: an accent, a joiner, a variation selector.
fn joins(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}')
}

/// A script with no spaces: every character is a word.
pub(super) fn alone(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}')
}

/// The words, signs and breaks of a drawn text; breaks in a row are one.
pub(super) fn tokens(chars: &[Drawn]) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut word: Option<(String, Range<usize>)> = None;
    let close = |word: &mut Option<(String, Range<usize>)>, out: &mut Vec<Token>| {
        if let Some((text, at)) = word.take() {
            out.push(Token::new(Kind::Word, text, at));
        }
    };
    for (i, &(c, ..)) in chars.iter().enumerate() {
        let letter = c.is_alphanumeric() || c == '_' || (joins(c) && word.is_some());
        if letter && !alone(c) {
            let w = word.get_or_insert_with(|| (String::new(), i..i));
            w.0.push(c);
            w.1.end = i + 1;
            continue;
        }
        close(&mut word, &mut out);
        if letter {
            out.push(Token::new(Kind::Word, c.to_string(), i..i + 1));
        } else if c == BREAK {
            if out.last().is_none_or(|t| t.kind != Kind::Break) {
                out.push(Token::edge(i));
            }
        } else if !c.is_whitespace() {
            out.push(Token::new(Kind::Sign, c.to_string(), i..i + 1));
        }
    }
    close(&mut word, &mut out);
    out
}

/// The words of a piece of source an anchor keeps around its quote. The piece may start and end
/// inside markup, so its marks go one by one: `*`, `` ` ``, `~`, the target of a link, the mark
/// of an item, a heading or a quote. `first`: the piece starts where a text does.
pub(super) fn context_tokens(piece: &str, first: bool) -> Vec<Token> {
    let chars: Vec<char> = piece.chars().collect();
    let mut out: Vec<Drawn> = Vec::new();
    let mut i = 0;
    if first {
        out.push((BREAK, 0, 0));
        i = line_mark(&chars, 0).0;
    }
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\r' | '*' | '`' | '~' | '[' => {}
            ']' if chars.get(i + 1) == Some(&'(') => {
                while i < chars.len() && chars[i] != ')' {
                    i += 1;
                }
            }
            ']' => {}
            '|' => out.push((BREAK, 0, 0)),
            '\n' => {
                let (next, mark) = line_mark(&chars, i + 1);
                out.push((if mark { BREAK } else { ' ' }, 0, 0));
                i = next;
                continue;
            }
            c => out.push((c, 0, 0)),
        }
        i += 1;
    }
    tokens(&out)
}

/// The first character of the words of the line at `i`, and whether the line starts a new
/// paragraph, item, heading or quote.
fn line_mark(chars: &[char], mut i: usize) -> (usize, bool) {
    let mut mark = false;
    loop {
        while matches!(chars.get(i), Some(' ' | '\t' | '\r')) {
            i += 1;
        }
        let digits = chars[i.min(chars.len())..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let space = |at: usize| chars.get(at).is_none_or(|c| *c == ' ');
        match chars.get(i) {
            Some('\n') => {
                mark = true;
                i += 1;
            }
            Some('-' | '+' | '*' | '>') if space(i + 1) => {
                mark = true;
                i += 1;
            }
            Some('#') => {
                mark = true;
                i += 1;
            }
            Some(_) if digits > 0 && matches!(chars.get(i + digits), Some('.' | ')')) && space(i + digits + 1) => {
                mark = true;
                i += digits + 1;
            }
            _ => return (i, mark),
        }
    }
}
