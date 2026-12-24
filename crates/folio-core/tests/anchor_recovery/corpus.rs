//! Reads the corpus: documents before and after an edit with the words marked by hand.

use folio_core::markdown::parse;
use folio_core::{Anchor, Content, Document, Part, PartKind};

/// Words in a document: the block, the part of a decision and the characters of its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub block: String,
    pub part: Option<Part>,
    pub start: usize,
    pub end: usize,
}

pub struct Case {
    pub group: &'static str,
    pub name: &'static str,
    pub anchor: Anchor,
    pub after: Document,
    /// `None`: the lookup must refuse.
    pub want: Option<Place>,
}

/// Takes the marks out of `text`: the characters that were between them.
fn unmark(text: &mut String) -> Option<(usize, usize)> {
    let open = text.find("[[")?;
    text.replace_range(open..open + 2, "");
    let close = text.find("]]").expect("a mark is closed");
    text.replace_range(close..close + 2, "");
    Some((text[..open].chars().count(), text[..close].chars().count()))
}

/// The document with no marks, and the words that were marked. `answer`: they are counted in the
/// answer of the decision, as an anchor older than the parts does it.
fn read(src: &str, answer: bool) -> (Document, Option<Place>) {
    let parsed = parse(&format!("---\nfolio: 1\n---\n\n{}", src.trim_start()));
    assert!(!parsed.has_errors(), "{:?}\n{src}", parsed.diagnostics);
    let mut doc = parsed.doc;
    let mut places = Vec::new();
    for b in &mut doc.blocks {
        let id = b.id.clone();
        let mut marked = |part: Option<Part>, text: &mut String| {
            if let Some((start, end)) = unmark(text) {
                let block = id.clone();
                places.push(Place {
                    block,
                    part,
                    start,
                    end,
                });
            }
        };
        match &mut b.content {
            Content::Text { text } => marked(None, text),
            Content::Decision(d) => {
                marked(Some(Part::of(PartKind::Question)), &mut d.question);
                marked(Some(Part::of(PartKind::Reason)), &mut d.reason);
                for o in &mut d.options {
                    let id = o.id.clone();
                    let part = id.map(|id| Part::option(PartKind::OptionText, id));
                    marked(part, &mut o.text);
                }
            }
        }
        if answer && let Some(p) = places.last_mut() {
            p.part = None;
        }
    }
    assert!(places.len() < 2, "one mark: {src}");
    (doc, places.pop())
}

pub fn cases() -> Vec<Case> {
    let files = [include_str!("corpus.txt"), include_str!("corpus_refuse.txt")];
    files
        .iter()
        .flat_map(|all| all.split("\n=== ").skip(1))
        .map(case)
        .collect()
}

fn case(src: &'static str) -> Case {
    let (head, rest) = src.split_once("\n--- before\n").expect("a before");
    let (before, after) = rest.split_once("\n--- after\n").expect("an after");
    let mut head = head.split(" | ");
    let (kind, group, name) = (head.next().unwrap(), head.next().unwrap(), head.next().unwrap());
    let answer = group == "old answer anchor";
    let (old, from) = read(before, answer);
    let from = from.unwrap_or_else(|| panic!("{name}: no words before"));
    let mut anchor = Anchor {
        part: from.part.clone(),
        ..Anchor::whole(&from.block)
    };
    let text = old.block(&from.block).unwrap().anchored_text(&anchor).unwrap();
    anchor = Anchor {
        part: from.part,
        ..Anchor::capture(&from.block, &text, from.start, from.end).unwrap()
    };
    let (after, want) = read(after, answer);
    assert_eq!(kind == "find", want.is_some(), "{name}: the heading and the mark agree");
    Case {
        group,
        name,
        anchor,
        after,
        want,
    }
}
