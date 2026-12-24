//! Attributes in braces, Pandoc-style: `{#id .class key=value key="a b" word «quote»}`.
//! Each token keeps its raw text, so an edit of one attribute leaves the others as the
//! person wrote them.

/// One attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tok {
    Id(String),
    Class(String),
    Pair(String, String),
    /// A bare word: `closed`, `rec`.
    Word(String),
    /// `«words»`: an anchor's quote.
    Quote(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub tok: Tok,
    /// The text as written; `None` for a token folio made.
    raw: Option<String>,
}

/// The attributes of one brace, in order.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AttrList {
    pub tokens: Vec<Token>,
}

/// Characters a value may hold without quotes.
fn plain_value(v: &str) -> bool {
    !v.is_empty() && !v.chars().any(|c| c.is_whitespace() || "\"{}\\«»=".contains(c))
}

fn escape(s: &str, quote: char) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

impl Tok {
    fn render(&self) -> String {
        match self {
            Tok::Id(id) => format!("#{id}"),
            Tok::Class(c) => format!(".{c}"),
            Tok::Pair(k, v) if plain_value(v) => format!("{k}={v}"),
            Tok::Pair(k, v) => format!("{k}=\"{}\"", escape(v, '"')),
            Tok::Word(w) => w.clone(),
            Tok::Quote(q) => format!("«{}»", escape(q, '»')),
        }
    }
}

struct Reader<'a> {
    s: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.s[self.at..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    /// A run of characters that end a bare token.
    fn word(&mut self) -> &str {
        let from = self.at;
        while let Some(c) = self.peek() {
            if c.is_whitespace() || "{}\"=«»".contains(c) {
                break;
            }
            self.bump();
        }
        &self.s[from..self.at]
    }

    /// The rest of an escaped string, through the closing `end`.
    fn escaped(&mut self, end: char) -> Option<String> {
        let mut out = String::new();
        loop {
            match self.bump()? {
                '\\' => match self.bump()? {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    c => out.push(c),
                },
                c if c == end => return Some(out),
                c => out.push(c),
            }
        }
    }

    fn token(&mut self) -> Option<Tok> {
        match self.peek()? {
            '#' | '.' => {
                let mark = self.bump()?;
                let w = self.word().to_string();
                if w.is_empty() {
                    return None;
                }
                Some(if mark == '#' { Tok::Id(w) } else { Tok::Class(w) })
            }
            '«' => {
                self.bump();
                self.escaped('»').map(Tok::Quote)
            }
            _ => {
                let key = self.word().to_string();
                if key.is_empty() {
                    return None;
                }
                if self.peek() != Some('=') {
                    return Some(Tok::Word(key));
                }
                self.bump();
                let value = if self.peek() == Some('"') {
                    self.bump();
                    self.escaped('"')?
                } else {
                    let v = self.word().to_string();
                    if v.is_empty() {
                        return None;
                    }
                    v
                };
                Some(Tok::Pair(key, value))
            }
        }
    }
}

/// Parses a brace at the start of `s`; returns the list and the bytes through `}`.
pub fn parse_braced(s: &str) -> Option<(AttrList, usize)> {
    let mut r = Reader { s, at: 0 };
    if r.bump()? != '{' {
        return None;
    }
    let mut tokens = Vec::new();
    loop {
        while r.peek().is_some_and(char::is_whitespace) {
            r.bump();
        }
        if r.peek()? == '}' {
            r.bump();
            return Some((AttrList { tokens }, r.at));
        }
        let from = r.at;
        let tok = r.token()?;
        let raw = s[from..r.at].to_string();
        if !r.peek().is_some_and(|c| c.is_whitespace() || c == '}') {
            return None;
        }
        tokens.push(Token { tok, raw: Some(raw) });
    }
}

/// A brace that is all of `s` but surrounding spaces.
pub fn parse_whole(s: &str) -> Option<AttrList> {
    let t = s.trim();
    let (list, n) = parse_braced(t)?;
    (n == t.len()).then_some(list)
}

/// The trailing brace of a line: the attributes and the byte where the brace starts.
/// Only a brace that runs to the end of the line counts.
pub fn trailing(s: &str) -> Option<(AttrList, usize)> {
    let end = s.trim_end().len();
    s[..end].match_indices('{').find_map(|(i, _)| {
        parse_braced(&s[i..end])
            .filter(|(_, n)| i + n == end)
            .map(|(l, _)| (l, i))
    })
}

impl AttrList {
    pub fn new(id: &str) -> AttrList {
        let mut l = AttrList::default();
        l.push(Tok::Id(id.to_string()));
        l
    }

    fn push(&mut self, tok: Tok) {
        self.tokens.push(Token { tok, raw: None });
    }

    pub fn render(&self) -> String {
        let parts: Vec<String> = self
            .tokens
            .iter()
            .map(|t| t.raw.clone().unwrap_or_else(|| t.tok.render()))
            .collect();
        format!("{{{}}}", parts.join(" "))
    }

    pub fn id(&self) -> Option<&str> {
        self.tokens.iter().find_map(|t| match &t.tok {
            Tok::Id(id) => Some(id.as_str()),
            _ => None,
        })
    }

    /// Sets the id (after the other attributes when there was none), or removes it.
    pub fn set_id(&mut self, id: Option<&str>) {
        if self.id() == id {
            return;
        }
        self.retain(|t| !matches!(t, Tok::Id(_)));
        if let Some(id) = id {
            self.push(Tok::Id(id.to_string()));
        }
    }

    pub fn classes(&self) -> impl Iterator<Item = &str> {
        self.tokens.iter().filter_map(|t| match &t.tok {
            Tok::Class(c) => Some(c.as_str()),
            _ => None,
        })
    }

    pub fn has_class(&self, name: &str) -> bool {
        self.classes().any(|c| c == name)
    }

    pub fn set_class(&mut self, name: &str, on: bool) {
        if on && !self.has_class(name) {
            self.push(Tok::Class(name.to_string()));
        } else if !on {
            self.tokens.retain(|t| t.tok != Tok::Class(name.to_string()));
        }
    }

    pub fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.tokens.iter().filter_map(|t| match &t.tok {
            Tok::Pair(k, v) => Some((k.as_str(), v.as_str())),
            _ => None,
        })
    }

    pub fn pair(&self, key: &str) -> Option<&str> {
        self.pairs().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    /// Sets, changes or removes `key`; an unchanged value keeps its raw text.
    pub fn set_pair(&mut self, key: &str, value: Option<&str>) {
        let at = self
            .tokens
            .iter()
            .position(|t| matches!(&t.tok, Tok::Pair(k, _) if k == key));
        match (at, value) {
            (Some(i), Some(v)) => {
                if self.pair(key) != Some(v) {
                    self.tokens[i] = Token {
                        tok: Tok::Pair(key.to_string(), v.to_string()),
                        raw: None,
                    };
                }
            }
            (None, Some(v)) => self.push(Tok::Pair(key.to_string(), v.to_string())),
            (_, None) => self.tokens.retain(|t| !matches!(&t.tok, Tok::Pair(k, _) if k == key)),
        }
    }

    pub fn has_word(&self, w: &str) -> bool {
        self.tokens.iter().any(|t| t.tok == Tok::Word(w.to_string()))
    }

    pub fn set_word(&mut self, w: &str, on: bool) {
        if on && !self.has_word(w) {
            self.push(Tok::Word(w.to_string()));
        } else if !on {
            self.tokens.retain(|t| t.tok != Tok::Word(w.to_string()));
        }
    }

    pub fn quote(&self) -> Option<&str> {
        self.tokens.iter().find_map(|t| match &t.tok {
            Tok::Quote(q) => Some(q.as_str()),
            _ => None,
        })
    }

    /// Sets the quote right after the id, or removes it.
    pub fn set_quote(&mut self, quote: Option<&str>) {
        let at = self.tokens.iter().position(|t| matches!(t.tok, Tok::Quote(_)));
        match (at, quote) {
            (Some(i), Some(q)) => {
                if self.quote() != Some(q) {
                    self.tokens[i] = Token {
                        tok: Tok::Quote(q.to_string()),
                        raw: None,
                    };
                }
            }
            (None, Some(q)) => {
                let after_id = self
                    .tokens
                    .iter()
                    .position(|t| matches!(t.tok, Tok::Id(_)))
                    .map_or(0, |i| i + 1);
                self.tokens.insert(
                    after_id,
                    Token {
                        tok: Tok::Quote(q.to_string()),
                        raw: None,
                    },
                );
            }
            (_, None) => self.tokens.retain(|t| !matches!(t.tok, Tok::Quote(_))),
        }
    }

    /// Keeps only the tokens `keep` accepts (unknown ones the caller carries over).
    pub fn retain(&mut self, keep: impl Fn(&Tok) -> bool) {
        self.tokens.retain(|t| keep(&t.tok));
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("{#goal .goal}", "goal")]
    #[case("{#r1 .decision waits=norec by=person@3fa9}", "r1")]
    #[case("{  #t0001.1   «a \\» b» ctx=\"x|y\\\"|z\" closed }", "t0001.1")]
    fn braces_parse_with_ids(#[case] s: &str, #[case] id: &str) {
        let l = parse_whole(s).unwrap();
        assert_eq!(l.id(), Some(id));
        assert_eq!(
            l.render(),
            s.trim().replace("{  ", "{").replace("   ", " ").replace(" }", "}")
        );
    }

    #[test]
    fn quotes_and_values_unescape() {
        let l = parse_whole("{#t0001.1 «a \\» b\\nc» ctx=\"x|y\\\"|z\" closed}").unwrap();
        assert_eq!(l.quote(), Some("a » b\nc"));
        assert_eq!(l.pair("ctx"), Some("x|y\"|z"));
        assert!(l.has_word("closed"));
    }

    #[rstest]
    #[case("{#a")]
    #[case("{#a b=}")]
    #[case("{#a «x}")]
    #[case("{#a \"x\"}")]
    #[case("{# }")]
    fn broken_braces_do_not_parse(#[case] s: &str) {
        assert!(parse_whole(s).is_none());
    }

    #[test]
    fn a_trailing_brace_must_end_the_line() {
        let (l, at) = trailing("## Plan {#p1 .x}  ").unwrap();
        assert_eq!((l.id(), at), (Some("p1"), 8));
        assert!(trailing("## Plan {#p1} more").is_none());
        assert!(trailing("## {weird} Plan {#p1}").is_some_and(|(l, _)| l.id() == Some("p1")));
    }

    #[test]
    fn an_edit_keeps_the_other_tokens_as_written() {
        let mut l = parse_whole("{#p1   .x key=\"a b\"  waits=scope}").unwrap();
        l.set_pair("waits", Some("norec"));
        l.set_class("rewrite", true);
        l.set_quote(Some("q"));
        assert_eq!(l.render(), "{#p1 «q» .x key=\"a b\" waits=norec .rewrite}");
        l.set_pair("waits", None);
        l.set_class("x", false);
        l.set_quote(None);
        assert_eq!(l.render(), "{#p1 key=\"a b\" .rewrite}");
    }

    proptest! {
        #[test]
        fn any_value_round_trips(v in "\\PC{0,12}", q in "\\PC{0,12}") {
            let mut l = AttrList::new("x");
            l.set_pair("k", Some(&v));
            l.set_quote(Some(&q));
            let back = parse_whole(&l.render()).unwrap();
            prop_assert_eq!(back.pair("k"), Some(v.as_str()));
            prop_assert_eq!(back.quote(), Some(q.as_str()));
        }
    }
}
