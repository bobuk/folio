//! Search in the document's own words (SPEC §7): literal, in any case. The words are searched as
//! the page draws them, in document order: the title, the TL;DR, the preamble, then each block
//! before its threads. A match is kept by the field it is in, so a reload of the document
//! never moves the person to another match that took its number.

use std::ops::Range;

use folio_core::{Anchor, Author, Content, Document, MessageId, Resolution, SuggestionId, byte_range, char_range};
use rune::{El, Key, KeyEvent, TextEdit, Tx};
use rune_kit::Kit;
use rune_kit::markdown::{Highlight, Rendered};

use crate::instructions;
use crate::navigation::Back;
use crate::places::{Target, thread_of};
use crate::texts::Lang;
use crate::threads;
use crate::win::Window;

/// The key of the match the person is on.
pub(crate) const HIT: &str = "search-hit";

/// A text of the document that is searched. An option is named by its label (and which of the
/// same labels it is), not by its place in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Title,
    /// A line of the TL;DR by the key of its words.
    Tldr(&'static str),
    Preamble,
    Heading(String),
    Body(String),
    Question(String),
    Label(String, String, usize),
    Words(String, String, usize),
    Own(String),
    Reason(String),
    Message(MessageId),
    /// The agent's report on activation N, from 1, of an instruction.
    Report(MessageId, usize),
    Suggestion(SuggestionId),
}

impl Field {
    /// The place the page goes to for a match in this field; the head of the page has none.
    fn target(&self) -> Option<Target> {
        match self {
            Field::Title | Field::Tldr(_) | Field::Preamble => None,
            Field::Heading(b)
            | Field::Body(b)
            | Field::Question(b)
            | Field::Label(b, ..)
            | Field::Words(b, ..)
            | Field::Own(b)
            | Field::Reason(b) => Some(Target::Block(b.clone())),
            Field::Message(m) | Field::Report(m, _) => Some(Target::Message(m.clone())),
            Field::Suggestion(s) => Some(Target::Suggestion(s.clone())),
        }
    }
}

/// One match: the bytes it covers in the source of its field, several when markup stands
/// between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub field: Field,
    /// The field's place in the document's order.
    place: usize,
    pub ranges: Vec<Range<usize>>,
}

impl Hit {
    fn start(&self) -> usize {
        self.ranges.first().map_or(0, |r| r.start)
    }
}

#[derive(Default)]
pub(crate) struct Search {
    /// The panel is open; what had the focus before it.
    pub open: Option<Back>,
    pub edit: TextEdit,
    pub hits: Vec<Hit>,
    pub active: Option<usize>,
}

/// A field with the source it is drawn from.
struct Source {
    field: Field,
    text: String,
    /// Drawn as Markdown, else as it is.
    markdown: bool,
    /// The first bytes of `text` that are not the document's (the name before a message).
    skip: usize,
}

/// The number of option `i` among the options with its label.
pub(crate) fn nth(d: &folio_core::Decision, i: usize) -> usize {
    let label = &d.options[i].label;
    d.options[..i].iter().filter(|o| &o.label == label).count()
}

impl Source {
    fn plain(field: Field, text: &str) -> Source {
        Source {
            field,
            text: text.to_owned(),
            markdown: false,
            skip: 0,
        }
    }

    fn markdown(field: Field, text: &str) -> Source {
        Source {
            markdown: true,
            ..Source::plain(field, text)
        }
    }
}

/// How the window of this host draws the document.
#[derive(Clone, Copy, Default)]
struct Draws {
    /// The agent's reports are on the page ([`crate::Host::instructions`]).
    reports: bool,
    /// The parts of a decision are Markdown ([`crate::Host::decision_parts`]).
    parts: bool,
}

/// Every searched text, in the order of the page. One with no words is not drawn.
fn sources(d: &Document, lang: Lang, draws: Draws) -> Vec<Source> {
    let part = if draws.parts { Source::markdown } else { Source::plain };
    let line = |l: &Option<String>| l.clone().unwrap_or_default();
    let mut out = vec![
        Source::plain(Field::Title, &line(&d.meta.title)),
        Source::plain(Field::Tldr("decided"), &d.tldr.decided),
        Source::plain(Field::Tldr("from_you"), &line(&d.tldr.from_you)),
        Source::plain(Field::Tldr("risk"), &line(&d.tldr.risk)),
        Source::markdown(Field::Preamble, &d.preamble),
    ];
    for b in &d.blocks {
        let id = || b.id.clone();
        out.push(Source::plain(Field::Heading(id()), &line(&b.heading)));
        match &b.content {
            Content::Text { text } => out.push(Source::markdown(Field::Body(id()), text)),
            Content::Decision(dec) => {
                out.push(part(Field::Question(id()), &dec.question));
                for (i, o) in dec.options.iter().enumerate() {
                    let (label, n) = (o.label.clone(), nth(dec, i));
                    out.push(part(Field::Label(id(), label.clone(), n), &o.label));
                    out.push(part(Field::Words(id(), label, n), &o.text));
                }
                out.push(part(Field::Own(id()), &line(&dec.own)));
                out.push(part(Field::Reason(id()), &dec.reason));
            }
        }
        for t in d.threads.iter().filter(|t| t.block() == b.id) {
            for m in &t.messages {
                let said = |field, who: &str, words: &str| {
                    let (text, skip) = threads::drawn(who, words);
                    Source {
                        skip,
                        ..Source::markdown(field, &text)
                    }
                };
                out.push(said(Field::Message(m.id.clone()), threads::who(m, lang), &m.text));
                let mine = draws.reports && m.author == Author::Person;
                for (i, a) in m.activations.iter().enumerate().filter(|_| mine) {
                    if let (Some(who), Some(r)) = (instructions::report_name(m, i + 1, lang), &a.report) {
                        out.push(said(Field::Report(m.id.clone(), i + 1), &who, &r.text));
                    }
                }
            }
            let suggestions = t.suggestions.iter();
            out.extend(suggestions.map(|s| Source::plain(Field::Suggestion(s.id.clone()), &s.text)));
        }
    }
    out.retain(|s| !s.text.trim().is_empty());
    out
}

/// The letters of `t` in lower case, each with the bytes of the letter it came from.
fn folded(t: &str) -> Vec<(char, Range<usize>)> {
    let mut out = Vec::with_capacity(t.len());
    for (at, c) in t.char_indices() {
        let bytes = at..at + c.len_utf8();
        // The Greek final sigma is the same letter.
        out.extend(
            c.to_lowercase()
                .map(|l| (if l == 'ς' { 'σ' } else { l }, bytes.clone())),
        );
    }
    out
}

/// The places of `query` in `t`, in any case, from left to right; none lies over another.
fn find(t: &str, query: &str) -> Vec<Range<usize>> {
    let (text, want) = (folded(t), folded(query));
    let mut out = Vec::new();
    let mut i = 0;
    while !want.is_empty() && i + want.len() <= text.len() {
        let part = &text[i..i + want.len()];
        // Whole letters only: «İ» is two letters in lower case.
        let whole = (i == 0 || text[i - 1].1 != part[0].1)
            && text
                .get(i + want.len())
                .is_none_or(|next| next.1 != part[want.len() - 1].1);
        if whole && part.iter().zip(&want).all(|(a, b)| a.0 == b.0) {
            out.push(part[0].1.start..part[want.len() - 1].1.end);
            i += want.len();
        } else {
            i += 1;
        }
    }
    out
}

impl Source {
    /// The matches, as bytes of the source. Markdown is searched as it is drawn: a match goes over
    /// the marks of bold or code, and never from one paragraph into the next.
    fn find(&self, query: &str) -> Vec<Vec<Range<usize>>> {
        if !self.markdown {
            return find(&self.text, query).into_iter().map(|r| vec![r]).collect();
        }
        let drawn = Rendered::new(&self.text);
        let mut out = Vec::new();
        for (i, t) in drawn.texts().enumerate() {
            let skip = if i == 0 { self.skip.min(t.len()) } else { 0 };
            for r in find(&t[skip..], query) {
                let ranges = drawn.source_ranges(&self.text, i, r.start + skip..r.end + skip);
                if !ranges.is_empty() {
                    out.push(ranges);
                }
            }
        }
        out
    }
}

fn hits(sources: &[Source], query: &str) -> Vec<Hit> {
    let mut out = Vec::new();
    for (place, s) in sources.iter().enumerate() {
        out.extend(s.find(query).into_iter().map(|ranges| Hit {
            field: s.field.clone(),
            place,
            ranges,
        }));
    }
    out
}

/// The first match at or after byte `start` of the field at `place`, else the first of all.
fn from(hits: &[Hit], place: usize, start: usize) -> Option<usize> {
    let after = hits.iter().position(|h| (h.place, h.start()) >= (place, start));
    after.or((!hits.is_empty()).then_some(0))
}

/// Where the match `was` of the texts `old` is among `hits` of the texts `new`: the same words in
/// the same field, by what stands around them (true); else the next match after its place (false).
fn follow(was: &Hit, old: &[Source], new: &[Source], hits: &[Hit]) -> Option<(usize, bool)> {
    let place = |s: &Source| new.iter().position(|n| n.field == s.field);
    let Some((source, now)) = old.get(was.place).and_then(|s| Some((s, place(s)?))) else {
        // The field is gone: from the next one that is still there.
        let next = old.iter().skip(was.place).find_map(place);
        return from(hits, next.unwrap_or(0), 0).map(|i| (i, false));
    };
    let end = was.ranges.last().map_or(0, |r| r.end);
    let chars = char_range(&source.text, was.start()..end);
    let text = &new[now].text;
    let at = Anchor::capture("", &source.text, chars.start, chars.end).map(|a| a.resolve(text));
    let start = match at {
        Some(Resolution::Resolved { start, end }) => byte_range(text, start..end).start,
        _ => was.start(),
    };
    from(hits, now, start).map(|i| (i, (hits[i].place, hits[i].start()) == (now, start)))
}

impl Window {
    fn draws(&self) -> Draws {
        Draws {
            reports: self.instructions,
            parts: self.decision_parts(),
        }
    }

    /// Opens the search, or goes back to its field; `back` is what had the focus.
    pub(crate) fn open_search(&mut self, back: Back, tx: &mut Tx) {
        let s = &mut self.nav.search;
        if s.open.is_none() {
            s.open = Some(back);
        }
        tx.focus("search-field", true);
    }

    pub(crate) fn close_search(&mut self, tx: &mut Tx) {
        if let Some(back) = std::mem::take(&mut self.nav.search).open {
            back.restore(tx);
        }
    }

    /// The query changed: the match goes on from where it was, else from the first one.
    pub(crate) fn typed_search(&mut self, tx: &mut Tx) {
        let found = hits(
            &sources(&self.snap.document, self.lang(), self.draws()),
            &self.nav.search.edit.text,
        );
        let s = &mut self.nav.search;
        let was = s.active.and_then(|i| s.hits.get(i)).map(|h| (h.place, h.start()));
        let (place, start) = was.unwrap_or_default();
        s.active = from(&found, place, start);
        s.hits = found;
        self.show_hit(tx);
    }

    /// The next match, or the one before; it goes round.
    pub(crate) fn step_search(&mut self, forward: bool, tx: &mut Tx) {
        let s = &mut self.nav.search;
        let n = s.hits.len();
        if n == 0 {
            return;
        }
        s.active = Some(match s.active {
            Some(i) if forward => (i + 1) % n,
            Some(i) => (i + n - 1) % n,
            None => 0,
        });
        self.show_hit(tx);
    }

    /// Takes the page to the match; a closed thread unfolds and stays closed. The focus stays in
    /// the search, and nothing is marked as looked at.
    fn show_hit(&mut self, tx: &mut Tx) {
        let s = &self.nav.search;
        let Some(field) = s.active.and_then(|i| s.hits.get(i)).map(|h| h.field.clone()) else {
            return;
        };
        // The words of a block being edited are in its field, not on the page.
        let edited = match (&field, &self.editor) {
            (Field::Body(b), Some(e)) if &e.block == b => Some(format!("edit-{b}")),
            _ => None,
        };
        self.arrive(field.target());
        tx.scroll_center_unless_visible_in("page", edited.unwrap_or_else(|| HIT.to_owned()));
    }

    /// A new snapshot came: the matches are found again, and the person stays on theirs. A closed
    /// thread unfolds for another match, or when this snapshot closed it; one the person folded
    /// over the same match stays folded. The page does not scroll.
    pub(crate) fn reload_search(&mut self, old: &Document, old_lang: Lang) {
        if self.nav.search.open.is_none() || self.nav.search.edit.text.is_empty() {
            return;
        }
        let draws = self.draws();
        let new = sources(&self.snap.document, self.lang(), draws);
        let s = &mut self.nav.search;
        let found = hits(&new, &s.edit.text);
        let now = match s.active.and_then(|i| s.hits.get(i)) {
            Some(was) => follow(was, &sources(old, old_lang, draws), &new, &found),
            None => from(&found, 0, 0).map(|i| (i, false)),
        };
        s.active = now.map(|(i, _)| i);
        s.hits = found;
        let Some((i, same)) = now else { return };
        let Some(target) = s.hits[i].field.target() else {
            return;
        };
        let was_closed = || {
            thread_of(old, &target)
                .and_then(|t| old.thread(&t))
                .is_some_and(|t| t.closed())
        };
        if !(same && was_closed()) {
            self.unfold(&target);
        }
    }

    /// The matches in `field`: their bytes, and whether the person is on it.
    pub(crate) fn hits_in(&self, field: &Field) -> Vec<(Vec<Range<usize>>, bool)> {
        let s = &self.nav.search;
        let mine = s.hits.iter().enumerate().filter(|(_, h)| &h.field == field);
        mine.map(|(i, h)| (h.ranges.clone(), s.active == Some(i))).collect()
    }

    /// The match the person is on, when it is in `field`.
    pub(crate) fn hit_in(&self, field: &Field) -> Option<Range<usize>> {
        let hits = self.hits_in(field);
        let (r, _) = hits.iter().find(|(_, on)| *on)?;
        Some(r.first()?.start..r.last()?.end)
    }
}

/// Highlights of Markdown, by the bytes of its source.
pub(crate) type Marks = Vec<(Vec<Range<usize>>, Highlight)>;

/// The matches of a field drawn as Markdown.
pub(crate) fn marks(s: &Window, field: &Field) -> Marks {
    let hits = s.hits_in(field).into_iter();
    hits.map(|(ranges, on)| {
        let mark = if on {
            Highlight::current().key(HIT)
        } else {
            Highlight::new()
        };
        (ranges, mark)
    })
    .collect()
}

/// The matches painted on a field drawn as it is.
pub(crate) fn paint(s: &Window, e: El, field: &Field, k: &Kit) -> El {
    paint_at(e, s.hits_in(field), k)
}

/// [`paint`] with the bytes given.
pub(crate) fn paint_at(e: El, hits: Vec<(Vec<Range<usize>>, bool)>, k: &Kit) -> El {
    // One selection goes over these words and over Markdown, so it has one colour.
    let e = e.selection_color(k.selection());
    if hits.is_empty() {
        return e;
    }
    let one = |(ranges, on): (Vec<Range<usize>>, bool)| {
        ranges.into_iter().map(move |r| {
            let mark = k.find_highlight(r, on);
            if on { mark.key(HIT) } else { mark }
        })
    };
    e.text_highlights(hits.into_iter().flat_map(one).collect::<Vec<_>>())
}

/// The keys of the search field: Enter goes on, ⇧Enter back; the host's parts come first. Enter
/// ends here, so it never sends a question or a reply.
pub(crate) fn on_key(s: &mut Window, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != Key::Enter {
        return false;
    }
    if !s.parts().on_key(s, ev, tx) {
        s.step_search(!ev.mods.shift, tx);
    }
    true
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::sample;

    fn words(t: &str, query: &str) -> Vec<String> {
        find(t, query).into_iter().map(|r| t[r].to_owned()).collect()
    }

    fn body(text: &str) -> Source {
        Source::markdown(Field::Body("a".into()), text)
    }

    #[test]
    fn any_case_matches_also_in_cyrillic() {
        assert_eq!(words("План, план и ПЛАН", "пЛан"), ["План", "план", "ПЛАН"]);
        assert_eq!(words("ΟΔΟΣ", "οδος"), ["ΟΔΟΣ"]);
    }

    #[test]
    fn a_query_is_literal_and_matches_do_not_overlap() {
        assert_eq!(words("a.c abc", "a.c"), ["a.c"]);
        assert_eq!(find("aaaa", "aa"), [0..2, 2..4]);
        assert!(find("aaa", "").is_empty());
        assert!(find("", "a").is_empty());
    }

    #[test]
    fn a_letter_that_grows_in_lower_case_matches_only_whole() {
        assert_eq!(words("İx", "i̇"), ["İ"]);
        assert!(find("İx", "i").is_empty());
    }

    #[test]
    fn markdown_is_searched_as_it_is_drawn() {
        let s = body("Это **очень** важно");
        let found = s.find("очень важно");
        let text: String = found[0].iter().map(|r| &s.text[r.clone()]).collect();
        assert_eq!((found.len(), text.as_str()), (1, "очень важно"));
        assert!(s.find("**").is_empty(), "the marks are not words");
        assert!(body("one\n\ntwo").find("one two").is_empty());
        assert!(body("[here](https://example.com)").find("example").is_empty());
    }

    #[test]
    fn the_name_before_a_message_is_not_searched() {
        let d = sample::document();
        let all = sources(&d, Lang::En, Draws::default());
        let m = all.iter().find(|s| matches!(s.field, Field::Message(_))).unwrap();
        assert!(m.text.starts_with("You: "), "{}", m.text);
        assert!(m.find("You").is_empty());
        assert_eq!(m.find("cm").len(), 1);
    }

    #[test]
    fn a_match_stays_on_its_words_when_the_text_grows_before_it() {
        let (old, new) = ([body("red cat, blue cat")], [body("cat and red cat, blue cat")]);
        let before = hits(&old, "cat");
        let after = hits(&new, "cat");
        assert_eq!(follow(&before[1], &old, &new, &after), Some((2, true)));
        assert_eq!(follow(&before[0], &old, &new, &after), Some((1, true)));
        assert_eq!(follow(&before[0], &old, &[], &[]), None);
    }

    proptest! {
        #[test]
        fn every_match_is_the_query_and_none_is_missed(t in "[aAбБς ]{0,30}", q in "[aAбБς ]{1,3}") {
            let found = find(&t, &q);
            let mut end = 0;
            for r in &found {
                prop_assert!(r.start >= end);
                end = r.end;
                prop_assert_eq!(t[r.clone()].to_lowercase(), q.to_lowercase());
            }
            prop_assert_eq!(found.is_empty(), !t.to_lowercase().contains(&q.to_lowercase()));
        }
    }
}
