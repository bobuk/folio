//! The parts of a decision as Markdown a question can be asked about (SPEC §7), headless and
//! with the pointer's own events: down, move, up at the place where the words are drawn.

mod common;
#[path = "decision_parts/draw.rs"]
mod draw;
#[path = "decision_parts/kept.rs"]
mod kept;
#[path = "decision_parts/layout.rs"]
mod layout;
#[path = "decision_parts/legacy.rs"]
mod legacy;
#[path = "decision_parts/pointer.rs"]
mod pointer;
#[path = "decision_parts/submit.rs"]
mod submit;

use common::*;
use folio_core::{
    Author, Block, Content, Decision, DecisionOption, Document, Kind, NewBlock, Op, PartKind, Policy, Tldr, apply,
};
use folio_ui::MemoryHost;

/// Markdown of every kind; «notes» is in the list and in the table, and in every part.
pub fn rich(name: &str) -> String {
    format!(
        "The {name} has **bold** words, `code` and [guide](https://example.com/{name}).\n\n\
         - first notes\n- second notes\n\n| name | words |\n| --- | --- |\n| cell | notes |"
    )
}

/// The parts of the test's decision: what, option, how [`rich`] names it.
pub const PARTS: [(PartKind, Option<usize>, &str); 5] = [
    (PartKind::Question, None, "question"),
    (PartKind::OptionLabel, Some(1), "label"),
    (PartKind::OptionText, Some(1), "text"),
    (PartKind::Own, None, "own"),
    (PartKind::Reason, None, "reason"),
];

pub fn option(label: &str, text: &str) -> DecisionOption {
    DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    }
}

pub fn decision(question: &str, options: Vec<DecisionOption>) -> Decision {
    Decision {
        question: question.into(),
        options,
        chosen: Some(0),
        own: None,
        recommended: Some(0),
        reason: String::new(),
        decided_by: Author::Agent,
        confirmed_at: None,
        waits: None,
        product: false,
    }
}

pub fn document(d: Decision) -> Document {
    let write = Op::agent(Kind::Write {
        tldr: Tldr::default(),
        blocks: vec![NewBlock {
            id: "store".into(),
            content: Content::Decision(d),
            depends_on: vec![],
            section: None,
            heading: None,
            attrs: Default::default(),
        }],
    });
    apply(&Document::default(), write, &Policy::standalone())
        .unwrap()
        .document
}

/// Every part is [`rich`]; the own answer only when `own`.
pub fn store(own: bool) -> Document {
    let mut d = decision(
        &rich("question"),
        vec![option("SQLite", "One file"), option(&rich("label"), &rich("text"))],
    );
    d.reason = rich("reason");
    let doc = document(d);
    if !own {
        return doc;
    }
    let own = Op::person(Kind::Own {
        block: "store".into(),
        text: rich("own"),
        base: None,
    });
    apply(&doc, own, &Policy::standalone()).unwrap().document
}

pub fn opened(doc: Document) -> Win {
    let host = MemoryHost::new(doc, Policy::standalone()).with_decision_parts();
    open(host, None, SIZE)
}

pub fn block(w: &Win) -> Block {
    w.host.document().block("store").unwrap().clone()
}

pub fn now(w: &Win) -> Decision {
    block(w).content.decision().unwrap().clone()
}

/// The key of a part's words.
pub fn key(kind: PartKind, option: Option<usize>) -> String {
    let option = option.map_or("x".into(), |i| i.to_string());
    format!("part-{kind}-{option}-store")
}

/// The agent rewrites the decision by `f`.
pub fn revise(d: &Document, f: impl FnOnce(&mut Decision)) -> Op {
    let b = d.block("store").unwrap();
    let mut new = b.content.decision().unwrap().clone();
    f(&mut new);
    Op::agent(Kind::Revise {
        block: "store".into(),
        base: b.content_version(),
        content: Content::Decision(new),
        depends_on: None,
        heading: None,
    })
}

impl Win {
    /// The quote of the open composer.
    pub fn quote(&self) -> Option<String> {
        self.rt.state.composer.as_ref().map(|c| c.anchor.quote.clone())
    }

    /// The words an element or its insides show.
    pub fn says(&self, key: &str) -> String {
        let els = self.rt.elements();
        let inside = els.iter().filter(|e| e.path.split('/').any(|p| p == key));
        inside.filter_map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
    }
}
