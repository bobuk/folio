//! The places of a document in the order of its page: sections, blocks, decisions, threads, their
//! messages and suggestions. A place is named by the ids of the document, never by a number, so
//! after a change it is found again or it is gone.

use std::ops::Range;

use folio_core::{Block, Body, Content, Document, MessageId, Passage, Section, SuggestionId, ThreadId};
use rune_kit::markdown::Rendered;

use crate::parts::block_key;

/// A place in the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// The blocks of one section that stand together and hold this block.
    Section(Section, String),
    Block(String),
    /// The row in the place of a removed block ([`crate::changes`]).
    Gone(String),
    /// The question and options of a block.
    Decision(String),
    Thread(ThreadId),
    Message(MessageId),
    Suggestion(SuggestionId),
}

/// The blocks as they stand on the page: a section's together, the others one by one.
pub(crate) fn groups(blocks: &[Block]) -> Vec<(Option<Section>, Range<usize>)> {
    let mut out: Vec<(Option<Section>, Range<usize>)> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        match out.last_mut() {
            Some((sec, r)) if sec.is_some() && *sec == b.section => r.end = i + 1,
            _ => out.push((b.section, i..i + 1)),
        }
    }
    out
}

/// The key of a section on the page; one that comes again is told apart by its first block.
pub(crate) fn section_key(d: &Document, sec: Section, first: &str) -> String {
    let words = crate::view::section_words(sec);
    match d.blocks.iter().find(|b| b.section == Some(sec)) {
        Some(b) if b.id != first => format!("section-{words}-{first}"),
        _ => format!("section-{words}"),
    }
}

/// Every place, in the order of the page.
pub(crate) fn order(d: &Document) -> Vec<Target> {
    let mut out = Vec::new();
    for (sec, r) in groups(&d.blocks) {
        if let Some(sec) = sec {
            out.push(Target::Section(sec, d.blocks[r.start].id.clone()));
        }
        for b in &d.blocks[r] {
            out.push(Target::Block(b.id.clone()));
            if b.content.decision().is_some() {
                out.push(Target::Decision(b.id.clone()));
            }
            for t in d.threads.iter().filter(|t| t.block() == b.id) {
                out.push(Target::Thread(t.id.clone()));
                out.extend(t.messages.iter().map(|m| Target::Message(m.id.clone())));
                out.extend(t.suggestions.iter().map(|s| Target::Suggestion(s.id.clone())));
            }
        }
    }
    out
}

/// Where `t` is in `order`. A section is found by its block, also when another came before it.
pub(crate) fn index(d: &Document, order: &[Target], t: &Target) -> Option<usize> {
    let Target::Section(sec, id) = t else {
        return order.iter().position(|o| o == t);
    };
    let at = d.blocks.iter().position(|b| &b.id == id && b.section == Some(*sec))?;
    let (_, r) = groups(&d.blocks).into_iter().find(|(_, r)| r.contains(&at))?;
    order
        .iter()
        .position(|o| *o == Target::Section(*sec, d.blocks[r.start].id.clone()))
}

/// The thread a place is in.
pub(crate) fn thread_of(d: &Document, t: &Target) -> Option<ThreadId> {
    let mut threads = d.threads.iter();
    let found = match t {
        Target::Thread(id) => threads.find(|t| &t.id == id),
        Target::Message(id) => threads.find(|t| t.message(id).is_some()),
        Target::Suggestion(id) => threads.find(|t| t.suggestions.iter().any(|s| &s.id == id)),
        _ => None,
    };
    found.map(|t| t.id.clone())
}

/// The block a place is in.
pub(crate) fn block_of(d: &Document, t: &Target) -> Option<String> {
    match t {
        Target::Section(_, b) | Target::Block(b) | Target::Decision(b) => Some(b.clone()),
        _ => d.thread(&thread_of(d, t)?).map(|t| t.block().to_owned()),
    }
}

/// The key of the element that takes the focus at a place.
pub(crate) fn place_key(d: &Document, t: &Target) -> String {
    match t {
        Target::Section(sec, b) => format!("{}-title", section_key(d, *sec, b)),
        Target::Block(b) => block_key(b),
        Target::Gone(b) => format!("gone-{b}"),
        Target::Decision(b) => format!("decision-{b}"),
        Target::Thread(t) => format!("thread-{t}"),
        Target::Message(m) => format!("msg-{m}"),
        Target::Suggestion(s) => format!("suggestion-{s}"),
    }
}

/// The first line of a text with words.
fn first(t: &str) -> Option<String> {
    t.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned)
}

/// The words of a line of Markdown, without its marks.
fn drawn(l: &str) -> Option<String> {
    Rendered::new(l).texts().find_map(first)
}

/// The name of a block that is not in the document: its heading, else its first line with words.
pub(crate) fn words_of(p: &Passage, parts: bool) -> Option<String> {
    let body = || match &p.body {
        Body::Text(t) => t.lines().find_map(drawn),
        Body::Decision(q) if parts => q.question.lines().find_map(drawn),
        Body::Decision(q) => first(&q.question),
    };
    p.heading.as_deref().and_then(first).or_else(body)
}

/// The name of a block in the outline: its heading, else its first line with words (a
/// decision's question first), else its id; `parts`: the page draws a decision as Markdown.
pub(crate) fn entry_words(b: &Block, parts: bool) -> String {
    let body = || match &b.content {
        Content::Text { text } => text.lines().find_map(drawn),
        Content::Decision(d) if parts => d.question.lines().chain(d.text().lines()).find_map(drawn),
        Content::Decision(d) => first(&d.question).or_else(|| first(&d.text())),
    };
    let heading = b.heading.as_deref().and_then(first);
    heading.or_else(body).unwrap_or_else(|| b.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    #[test]
    fn a_section_that_comes_again_is_another_place() {
        let mut d = sample::cm_draft();
        let id = |i: usize, d: &Document| d.blocks[i].id.clone();
        let last = d.blocks.len() - 1;
        d.blocks[last].section = Some(Section::Goal);
        let goals: Vec<Target> = order(&d)
            .into_iter()
            .filter(|t| matches!(t, Target::Section(Section::Goal, _)))
            .collect();
        assert_eq!(goals, [0, last].map(|i| Target::Section(Section::Goal, id(i, &d))));
        assert_ne!(place_key(&d, &goals[0]), place_key(&d, &goals[1]));
    }

    #[test]
    fn a_section_is_the_same_place_when_a_block_comes_before_its_first() {
        let mut d = sample::cm_draft();
        let what = Target::Section(Section::What, "where".into());
        let mut first = d.blocks[1].clone();
        first.id = "new".into();
        d.blocks.insert(1, first);
        let all = order(&d);
        let at = index(&d, &all, &what).expect("the section is gone");
        assert_eq!(all[at], Target::Section(Section::What, "new".into()));
    }

    #[test]
    fn a_question_drawn_as_markdown_names_its_block_without_its_marks() {
        let mut b = sample::document().blocks[0].clone();
        b.heading = None;
        let mut d = sample::document()
            .blocks
            .iter()
            .find_map(|b| b.content.decision().cloned())
            .unwrap();
        d.question = "\n**Where** do `notes` live?".into();
        b.content = Content::Decision(d);
        assert_eq!(entry_words(&b, true), "Where do notes live?");
        assert_eq!(entry_words(&b, false), "**Where** do `notes` live?");
    }

    #[test]
    fn a_block_with_no_heading_is_named_by_its_first_words_then_by_its_id() {
        let mut b = sample::document().blocks[0].clone();
        let mut named = |heading: Option<&str>, text: &str| {
            b.heading = heading.map(str::to_owned);
            b.content = Content::Text { text: text.into() };
            entry_words(&b, false)
        };
        assert_eq!(named(Some("Цель"), "Слова"), "Цель");
        assert_eq!(named(None, "\n\n**Как** устроено.\nДальше"), "Как устроено.");
        assert_eq!(named(Some(" "), "\n"), "goal");
    }
}
