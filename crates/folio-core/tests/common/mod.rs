//! Builders shared by the rule tests. Every test builds its own document in memory.
#![allow(dead_code)]

use folio_core::*;

pub fn text(id: &str, section: Option<Section>, words: &str, deps: &[&str]) -> NewBlock {
    NewBlock {
        id: id.into(),
        section,
        heading: None,
        attrs: Attrs::default(),
        depends_on: deps.iter().map(|d| d.to_string()).collect(),
        content: Content::Text { text: words.into() },
    }
}

pub fn decision_content(waits: Option<WaitReason>) -> Decision {
    Decision {
        question: "Where do drafts live?".into(),
        options: vec![
            DecisionOption {
                id: None,
                label: "a".into(),
                text: "Drafts live in the Board database.".into(),
            },
            DecisionOption {
                id: None,
                label: "b".into(),
                text: "Drafts live in files.".into(),
            },
        ],
        chosen: Some(0),
        own: None,
        recommended: Some(0),
        reason: "one store".into(),
        decided_by: Author::Agent,
        confirmed_at: None,
        waits,
        product: true,
    }
}

pub fn decision(id: &str, waits: Option<WaitReason>) -> NewBlock {
    NewBlock {
        id: id.into(),
        section: Some(Section::What),
        heading: None,
        attrs: Attrs::default(),
        depends_on: vec![],
        content: Content::Decision(decision_content(waits)),
    }
}

pub fn tldr(decided: &str) -> Tldr {
    Tldr {
        decided: decided.into(),
        from_you: None,
        risk: None,
    }
}

/// A written document: a goal, a decision `store` and a block `p1` that depends on it.
pub fn written(waits: Option<WaitReason>, policy: &Policy) -> Document {
    let op = Op::agent(Kind::Write {
        tldr: tldr("Drafts in SQLite."),
        blocks: vec![
            text("goal", Some(Section::Goal), "Keep Drafts.", &[]),
            decision("store", waits),
            text("p1", Some(Section::What), "A table per Draft.", &["store"]),
        ],
    });
    apply(&Document::default(), op, policy).unwrap().document
}

/// Applies an op that must apply.
pub fn ok(doc: &Document, op: Op, policy: &Policy) -> Document {
    apply(doc, op, policy).unwrap().document
}

pub fn ids(doc: &Document) -> Vec<&str> {
    doc.blocks.iter().map(|b| b.id.as_str()).collect()
}

pub fn version(doc: &Document, block: &str) -> ContentVersion {
    doc.block(block).unwrap().content_version()
}

pub fn pick(block: &str, option: usize) -> Op {
    Op::person(Kind::Pick {
        block: block.into(),
        option,
        base: None,
    })
}

pub fn edit(block: &str, words: &str) -> Op {
    Op::person(Kind::Edit {
        block: block.into(),
        base: None,
        text: words.into(),
    })
}

pub fn revise(doc: &Document, block: &str, words: &str) -> Op {
    Op::agent(Kind::Revise {
        block: block.into(),
        base: version(doc, block),
        content: Content::Text { text: words.into() },
        depends_on: None,
        heading: None,
    })
}

pub fn ask(block: &str, start: usize, end: usize, words: &str) -> Op {
    Op::person(Kind::Ask {
        thread: None,
        block: block.into(),
        range: Some(CharRange { start, end }),
        text: words.into(),
        kind: MessageKind::Question,
    })
}

pub fn t(n: u32) -> ThreadId {
    ThreadId::from_number(n).unwrap()
}
