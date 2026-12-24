//! A document with threads on its words, in the window that keeps them beside the words.

use folio_core::{
    Block, Content, Decision, DecisionOption, Document, Kind, MessageKind, Op, PartKind, PartRange, Policy, ThreadId,
};
use folio_ui::{Host, MemoryHost};

use super::{Win, open, text_block};

/// Room for the cards on the right of the text, and none.
pub const LANE: (f32, f32) = (1200.0, 1400.0);
pub const TIGHT: (f32, f32) = (640.0, 2400.0);

/// Text blocks the person has seen.
pub fn texts(blocks: &[(&str, &str)]) -> Document {
    Document {
        blocks: blocks.iter().map(|(id, t)| text_block(id, t)).collect(),
        ..Document::default()
    }
}

/// Four paragraphs of one block, and a block after it.
pub fn plan() -> Document {
    texts(&[
        (
            "plan",
            "The daemon reads every note at the start.\n\n\
             Then it builds an index of the words.\n\n\
             The index lives in memory only.\n\n\
             A second start builds it again.",
        ),
        ("after", "Backups are made at night."),
    ])
}

/// A decision of the agent with words in every part.
pub fn decision() -> Block {
    let option = |label: &str, text: &str| DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    };
    Block {
        content: Content::Decision(Decision {
            question: "Where does the index live?".into(),
            options: vec![
                option("SQLite", "One file with the words"),
                option("Plain files", "Many small files beside the notes"),
            ],
            chosen: Some(0),
            own: None,
            recommended: Some(0),
            reason: "It is easy to copy.".into(),
            decided_by: folio_core::Author::Agent,
            confirmed_at: None,
            waits: None,
            product: false,
        }),
        ..text_block("store", "")
    }
}

/// A host with the threads beside their words and questions on the parts of a decision.
pub fn host(doc: Document) -> MemoryHost {
    MemoryHost::new(doc, Policy::standalone())
        .with_decision_parts()
        .with_threads_beside()
}

pub fn opened(host: &MemoryHost, size: (f32, f32)) -> Win {
    open(host.clone(), None, size)
}

fn last(h: &MemoryHost) -> ThreadId {
    let d = h.document();
    d.threads.iter().max_by_key(|t| t.id.clone()).unwrap().id.clone()
}

/// The person asks about the first `words` of a text block, or about the whole of it.
pub fn ask(h: &MemoryHost, block: &str, words: Option<&str>) -> ThreadId {
    let text = h.document().block(block).unwrap().text();
    let range = words.map(|w| {
        let at = text.find(w).unwrap_or_else(|| panic!("no «{w}»"));
        let r = folio_core::char_range(&text, at..at + w.len());
        folio_core::CharRange {
            start: r.start,
            end: r.end,
        }
    });
    h.apply(Op::person(Kind::Ask {
        thread: None,
        block: block.into(),
        range,
        text: "Why?".into(),
        kind: MessageKind::Question,
    }))
    .unwrap();
    last(h)
}

/// The person asks about `words` in a part of the decision `store`.
pub fn ask_part(h: &MemoryHost, kind: PartKind, option: Option<usize>, words: &str) -> ThreadId {
    let doc = h.document();
    let d = doc.block("store").unwrap().content.decision().unwrap();
    let src = match (kind, option) {
        (PartKind::OptionLabel, Some(i)) => &d.options[i].label,
        (PartKind::OptionText, Some(i)) => &d.options[i].text,
        (PartKind::Question, _) => &d.question,
        _ => &d.reason,
    };
    let start = src.find(words).unwrap();
    let range = folio_core::CharRange {
        start,
        end: start + words.len(),
    };
    let words = match option {
        Some(i) => PartRange::of_option(d, kind, i, range),
        None => PartRange::new(d, kind, range),
    };
    h.apply(Op::person(Kind::AskPart {
        thread: None,
        block: "store".into(),
        words: words.unwrap(),
        text: "Why?".into(),
        kind: MessageKind::Question,
    }))
    .unwrap();
    last(h)
}

/// The agent writes the text of a block anew.
pub fn revise(h: &MemoryHost, block: &str, text: &str) {
    let base = h.document().block(block).unwrap().content_version();
    h.apply(Op::agent(Kind::Revise {
        block: block.into(),
        base,
        content: Content::Text { text: text.into() },
        depends_on: None,
        heading: None,
    }))
    .unwrap();
}

pub fn close(h: &MemoryHost, t: &ThreadId) {
    h.apply(Op::person(Kind::CloseThread { thread: t.clone() })).unwrap();
}

impl Win {
    pub fn card(&self, t: &ThreadId) -> [f32; 4] {
        self.rect(&format!("card-{t}"))
    }

    /// The first line of the drawn text with `words` in it.
    pub fn line(&self, words: &str) -> [f32; 4] {
        let els = self.rt.elements();
        let has = |e: &&rune::ElementInfo| e.text.as_deref().is_some_and(|t| t.contains(words));
        els.iter().find(has).unwrap_or_else(|| panic!("no «{words}»")).rect
    }
}
