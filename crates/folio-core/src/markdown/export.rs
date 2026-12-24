//! A clean copy of a document (SPEC §9.1): Markdown for people and tools that do not know
//! folio. The prose, the person's own metadata and lists stay byte for byte; what only folio
//! reads goes; a decision is its question with the answer. It is one pure function for a folio
//! file and for ordinary Markdown, so every caller gives the same text.

use std::collections::BTreeMap;
use std::ops::Range;

use super::attrs::{AttrList, Tok};
use super::decision;
use super::discussion;
use super::front::Front;
use super::lines::{self, Line, Shape};
use super::plain::Plain;
use super::render::{FLAG_CLASSES, KEYS, SECTION_CLASSES};
use super::threads::prefix;
use super::{BlockSpan, Parsed, Seg};
use crate::model::{Decision, Document};

/// The keys of the front matter that are folio's alone. A title and a TL;DR are the document's.
const OWN_KEYS: [&str; 3] = ["folio", "state", "done_at"];

/// What a clean copy has besides the text and the answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Include {
    /// The options that were not chosen, too.
    pub options: bool,
    /// The threads, each after its block, and those with no place at the end.
    pub discussion: bool,
}

/// The clean copy of `p`. A folio file with errors has none that can be trusted: the caller
/// refuses it first.
pub fn clean_copy(p: &Parsed, with: Include) -> String {
    let mut doc = p.doc.clone();
    if !doc.done() {
        doc.settle_anchors();
    }
    let mut c = Copy::new(p);
    let ends = match p.plain.as_deref() {
        Some(plain) => c.ordinary(plain, &doc, with),
        None => c.folio(p, &doc, with),
    };
    if with.discussion {
        c.discussion(p, &doc, &ends);
    }
    c.finish()
}

/// What becomes of a line.
#[derive(Clone, Debug)]
enum Fate {
    Keep,
    /// It goes, and one gap is left of the two around it.
    Drop,
    /// It goes, and its neighbours stay next to each other.
    Cut,
    /// This in its place.
    Put(String),
}

/// An option in the file: its lines, the character in its box, its brace.
struct Place {
    lines: Range<usize>,
    mark: Option<usize>,
    brace: Option<(Range<usize>, AttrList)>,
}

struct Copy<'a> {
    src: &'a str,
    eol: &'static str,
    lines: Vec<Line>,
    fate: Vec<Fate>,
    /// Lines right after a line, by its index.
    after: BTreeMap<usize, Vec<String>>,
    /// The same with a blank line before each group.
    apart: BTreeMap<usize, Vec<Vec<String>>>,
    /// Groups at the end of the file.
    last: Vec<Vec<String>>,
}

impl<'a> Copy<'a> {
    fn new(p: &'a Parsed) -> Copy<'a> {
        let src = p.source();
        let from = src.len() - src.trim_start_matches('\u{feff}').len();
        let lines = lines::split(src, from);
        Copy {
            src,
            eol: p.eol(),
            fate: vec![Fate::Keep; lines.len()],
            lines,
            after: BTreeMap::new(),
            apart: BTreeMap::new(),
            last: Vec::new(),
        }
    }

    /// The lines that start in `r`.
    fn range(&self, r: Range<usize>) -> Range<usize> {
        let at = |b: usize| self.lines.partition_point(|l| l.start < b);
        at(r.start)..at(r.end)
    }

    fn of(&self, pieces: &[Seg]) -> Vec<usize> {
        pieces.iter().flat_map(|s| self.range(s.range())).collect()
    }

    fn text(&self, line: usize) -> &'a str {
        self.lines[line].text(self.src)
    }

    fn drop(&mut self, lines: impl IntoIterator<Item = usize>) {
        for i in lines {
            self.fate[i] = Fate::Drop;
        }
    }

    /// The last line with words before line `end`.
    fn last_filled(&self, end: usize) -> Option<usize> {
        (0..end).rev().find(|&i| !self.lines[i].blank(self.src))
    }

    /// Ordinary Markdown: only the lists that are decisions change. Gives the last line of each
    /// block.
    fn ordinary(&mut self, p: &Plain, doc: &Document, with: Include) -> Vec<Option<usize>> {
        for piece in &p.pieces {
            let decision = doc.block(&piece.block).and_then(|b| b.content.decision());
            let (Some(live), Some(d)) = (&piece.live, decision) else {
                continue;
            };
            let place = |i: &super::checklist::Item| Place {
                lines: i.lines.0..i.lines.1 + 1,
                mark: Some(i.mark),
                brace: None,
            };
            let items: Vec<Place> = p.lists[live.list].items.iter().map(place).collect();
            // The own answer looks like an item of the list: with its bullet or the next number.
            let list = &p.lists[live.list].items;
            let bullet = |i: &super::checklist::Item| &self.src[self.lines[i.lines.0].start..i.mark - 1];
            let last = &list[list.len() - 1];
            let marker = match d.holds() || with.options {
                true => next(bullet(last)),
                false => bullet(&list[0]).to_string(),
            };
            self.decision(d, &items, last.lines.1, &format!("{marker}[x] "), with);
        }
        p.pieces.iter().map(|x| self.last_filled(x.body.1)).collect()
    }

    fn folio(&mut self, p: &Parsed, doc: &Document, with: Include) -> Vec<Option<usize>> {
        if let Some(f) = &p.map.front {
            self.front(f);
        }
        let shape = Shape::of(self.src, p.map.body_start);
        for i in self.range(p.map.body_start..self.src.len()) {
            let t = self.text(i);
            let escaped = t.starts_with('\\') && prefix(t.trim_start_matches('\\')).is_some();
            if escaped && !shape.in_code(self.lines[i].start) {
                self.fate[i] = Fate::Put(t[1..].to_string());
            }
        }
        for (span, b) in p.map.blocks.iter().zip(&p.doc.blocks) {
            self.heading(span);
            for t in &span.threads {
                let messages = t.messages.iter().map(|m| m.lines);
                let lines: Vec<Seg> = messages.chain(t.suggestions.iter().map(|s| s.lines)).collect();
                let lines = self.of(&lines);
                self.drop(lines);
            }
            let decision = doc.block(&b.id).and_then(|b| b.content.decision());
            if let (Some(ds), Some(d)) = (&span.decision, decision) {
                self.folio_decision(d, ds, with);
            }
        }
        let end = |b: &BlockSpan| self.last_filled(self.range(b.range.clone()).end);
        p.map.blocks.iter().map(end).collect()
    }

    fn front(&mut self, f: &Front) {
        let all = self.range(f.range.clone());
        for (key, r) in &f.keys {
            if OWN_KEYS.contains(&key.as_str()) {
                self.range(r.clone()).for_each(|i| self.fate[i] = Fate::Cut);
            }
        }
        let inside = all.start + 1..all.end - 1;
        let empty = |&i: &usize| matches!(self.fate[i], Fate::Cut) || self.lines[i].blank(self.src);
        if inside.clone().all(|i| empty(&i)) {
            self.drop(all);
        }
    }

    /// The heading without folio's attributes; none when it had nothing else.
    fn heading(&mut self, b: &BlockSpan) {
        let mut attrs = b.attrs.clone();
        attrs.retain(|t| match t {
            Tok::Id(_) => false,
            Tok::Class(c) => !SECTION_CLASSES.contains(&c.as_str()) && !FLAG_CLASSES.contains(&c.as_str()),
            Tok::Pair(k, _) => !KEYS.contains(&k.as_str()),
            _ => true,
        });
        let lines = self.range(b.head.range());
        let first = lines.start;
        let words = self.src[self.lines[first].start..b.brace.start].trim_end();
        if words.trim_matches([' ', '#']).is_empty() && attrs.tokens.is_empty() {
            self.drop(lines);
            return;
        }
        let text = match attrs.tokens.is_empty() {
            true => words.to_string(),
            false => format!("{words} {}", attrs.render()),
        };
        self.fate[first] = Fate::Put(text);
    }

    fn folio_decision(&mut self, d: &Decision, ds: &super::decision_edit::DecisionSpan, with: Include) {
        let mut items = Vec::new();
        for o in &ds.items {
            let lines = self.of(&o.lines);
            let (Some(&first), Some(&last)) = (lines.first(), lines.last()) else {
                return;
            };
            items.push(Place {
                lines: first..last + 1,
                mark: o.checked.map(|_| o.mark.start),
                brace: o.brace.clone(),
            });
        }
        let own = self.of(ds.own.as_deref().unwrap_or_default());
        let shown = d.holds() || with.options;
        let gone = if shown && d.own.is_some() {
            Fate::Cut
        } else {
            Fate::Drop
        };
        own.iter().for_each(|&i| self.fate[i] = gone.clone());
        // An own answer with no mark is not the answer: it is kept as the options are.
        if let Some(&first) = own.first().filter(|_| d.own.is_none() && shown) {
            let text = self.text(first).replacen("own:", "", 1).replace("]  ", "] ");
            if text.trim_end().ends_with(']') || text.trim().len() <= 1 {
                self.fate[first] = Fate::Drop;
            } else {
                own.iter().for_each(|&i| self.fate[i] = Fate::Keep);
                self.fate[first] = Fate::Put(text);
            }
        }
        let end = items.last().map(|i| i.lines.end - 1).into_iter().chain(own).max();
        if let Some(end) = end {
            self.decision(d, &items, end, "- [x] ", with);
        }
    }

    /// The options of `d` at `items`, and its own answer, with `marker`, after line `end`.
    fn decision(&mut self, d: &Decision, items: &[Place], end: usize, marker: &str, with: Include) {
        let settled = !d.holds();
        for (i, item) in items.iter().enumerate() {
            let chosen = settled && decision::marked(d, i);
            if settled && !chosen && !with.options {
                self.drop(item.lines.clone());
                continue;
            }
            self.option(d, i, item, chosen);
        }
        if let Some(own) = &d.own {
            // An answer that waits for the person again is one more thing to choose from.
            let marker = if settled {
                marker.to_string()
            } else {
                marker.replace("[x]", "[ ]")
            };
            self.after.insert(end, decision::render_answer(&marker, own));
        }
    }

    /// The first line of an option: its box, and no attributes of folio.
    fn option(&mut self, d: &Decision, i: usize, item: &Place, chosen: bool) {
        let line = self.lines[item.lines.start];
        let mut text = self.text(item.lines.start).to_string();
        if let Some((r, attrs)) = &item.brace {
            let mut rest = attrs.clone();
            rest.retain(|t| match t {
                Tok::Id(_) => false,
                Tok::Pair(k, _) => k != "label",
                t => *t != Tok::Word("rec".into()),
            });
            text.truncate(r.start - line.start);
            text.truncate(text.trim_end().len());
            if !rest.tokens.is_empty() {
                text = format!("{text} {}", rest.render());
            }
            // A label the brace had is a word people read: it goes before the text, as short ones.
            let after = item.mark.map(|m| m + 2 - line.start);
            if let (Some(_), Some(at)) = (attrs.pair("label"), after) {
                let at = at.min(text.len());
                text.insert_str(at, &format!(" {})", d.options[i].label));
            }
        }
        if let Some(mark) = item.mark {
            let at = mark - line.start;
            let was = text[at..].starts_with(['x', 'X']);
            if was != chosen {
                text.replace_range(at..at + 1, if chosen { "x" } else { " " });
            }
        }
        self.fate[item.lines.start] = Fate::Put(text);
    }

    /// The threads after their blocks, whose last lines are `ends`; the others at the end.
    fn discussion(&mut self, p: &Parsed, doc: &Document, ends: &[Option<usize>]) {
        let mut apart = Vec::new();
        for t in &doc.threads {
            let found = doc.find(&t.anchor);
            let words = discussion::thread(t, &found);
            let block = found.block().and_then(|id| doc.blocks.iter().position(|b| b.id == id));
            match block.and_then(|i| *ends.get(i)?) {
                Some(line) => self.apart.entry(line).or_default().push(words),
                None => apart.push(words),
            }
        }
        apart.extend(p.lost_choices().iter().map(discussion::lost));
        if !apart.is_empty() {
            self.last.push(vec!["## Detached discussions".to_string()]);
            self.last.extend(apart);
        }
    }

    fn finish(self) -> String {
        let mut out = Text {
            eol: self.eol,
            ..Text::default()
        };
        for (i, l) in self.lines.iter().enumerate() {
            let brk = &self.src[l.end..l.next];
            match &self.fate[i] {
                Fate::Keep => out.line(l.text(self.src), brk),
                Fate::Put(text) => out.line(text, brk),
                Fate::Drop => out.dropped = true,
                Fate::Cut => {}
            }
            for text in self.after.get(&i).into_iter().flatten() {
                out.line(text, self.eol);
            }
            for group in self.apart.get(&i).into_iter().flatten() {
                out.apart(group);
            }
        }
        for group in &self.last {
            out.apart(group);
        }
        let bom = &self.src[..self.lines.first().map_or(self.src.len(), |l| l.start)];
        format!("{bom}{}", out.finish(self.src.ends_with('\n') || self.src.is_empty()))
    }
}

/// The marker of the item after one with `marker`: `- ` as it is, `2. ` as `3. `.
fn next(marker: &str) -> String {
    let digits: String = marker.trim_start().chars().take_while(char::is_ascii_digit).collect();
    match digits.parse::<u32>() {
        Ok(n) => marker.replacen(&digits, &(n + 1).to_string(), 1),
        Err(_) => marker.to_string(),
    }
}

/// The text as it grows, line by line.
#[derive(Default)]
struct Text {
    eol: &'static str,
    lines: Vec<(String, String)>,
    /// Lines went right before the next one.
    dropped: bool,
    /// A group with a blank line around it was the last.
    group: bool,
}

impl Text {
    fn blank_last(&self) -> bool {
        self.lines.last().is_none_or(|(t, _)| t.trim().is_empty())
    }

    fn pop_blank(&mut self) {
        while self.lines.last().is_some_and(|(t, _)| t.trim().is_empty()) {
            self.lines.pop();
        }
    }

    fn push(&mut self, text: &str, brk: &str) {
        if let Some((_, b)) = self.lines.last_mut().filter(|(_, b)| b.is_empty()) {
            b.push_str(self.eol);
        }
        self.lines.push((text.to_string(), brk.to_string()));
    }

    /// One line. Where lines went, one gap is left of the two around them.
    fn line(&mut self, text: &str, brk: &str) {
        let blank = text.trim().is_empty();
        if self.dropped && blank {
            self.pop_blank();
            if self.lines.is_empty() {
                return;
            }
        } else if (self.dropped || self.group) && !blank && !self.blank_last() {
            self.push("", self.eol);
        }
        (self.dropped, self.group) = (false, false);
        self.push(text, brk);
    }

    fn apart(&mut self, group: &[String]) {
        self.pop_blank();
        if !self.lines.is_empty() {
            self.push("", self.eol);
        }
        for text in group {
            self.push(text, self.eol);
        }
        (self.dropped, self.group) = (false, true);
    }

    fn finish(mut self, newline: bool) -> String {
        if self.dropped {
            self.pop_blank();
        }
        if let Some((_, brk)) = self.lines.last_mut() {
            match newline {
                true if brk.is_empty() => brk.push_str(self.eol),
                false => brk.clear(),
                true => {}
            }
        }
        self.lines.into_iter().map(|(t, b)| t + &b).collect()
    }
}
