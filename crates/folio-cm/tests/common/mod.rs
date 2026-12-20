//! Builders ported from CM's draft_tests.rs, and CM's own readiness as the reference.
#![allow(dead_code)]

use folio_cm::CmDraft;
use folio_cm::wire::*;

/// cm-model's `Draft::readiness`, as it is, over CM's JSON: the reference folio's
/// readiness must match.
pub fn reference_readiness(d: &Draft) -> Readiness {
    let decisions = d.blocks.iter().filter_map(|b| match &b.content {
        BlockContent::Decision(x) => Some((b, x)),
        BlockContent::Text { .. } => None,
    });
    Readiness {
        waiting: decisions
            .filter(|(_, x)| x.waiting() || (x.chosen.is_none() && x.own.is_none()))
            .map(|(b, _)| b.id.clone())
            .collect(),
        rewriting: d.blocks.iter().filter(|b| b.rewrite).map(|b| b.id.clone()).collect(),
        open_comments: d
            .comments
            .iter()
            .filter(|c| c.thread.last().is_some_and(|m| m.author == DraftAuthor::Person))
            .map(|c| c.id)
            .collect(),
        empty: d.blocks.is_empty(),
    }
}

pub fn text(id: &str, section: Section, words: &str, deps: &[&str]) -> NewBlock {
    NewBlock {
        id: id.into(),
        section,
        depends_on: deps.iter().map(|d| d.to_string()).collect(),
        content: BlockContent::Text { text: words.into() },
    }
}

pub fn decision(id: &str, waits: Option<WaitReason>) -> NewBlock {
    NewBlock {
        id: id.into(),
        section: Section::WhatWeDo,
        depends_on: vec![],
        content: BlockContent::Decision(Decision {
            question: "Where do drafts live?".into(),
            options: vec![
                DraftOption {
                    label: "SQLite".into(),
                    text: "Drafts live in the Board database.".into(),
                },
                DraftOption {
                    label: "Files".into(),
                    text: "Drafts live in files.".into(),
                },
            ],
            chosen: Some(0),
            own: None,
            recommended: Some(0),
            reason: "one store".into(),
            decided_by: DraftAuthor::Analyst,
            waits,
            product: true,
        }),
    }
}

pub fn tldr(decided: &str) -> Tldr {
    Tldr {
        decided: decided.into(),
        from_you: None,
        risk: None,
    }
}

pub fn write_op() -> AnalystOp {
    AnalystOp::Write {
        tldr: tldr("Drafts in SQLite."),
        blocks: vec![],
    }
}

pub fn written(waits: Option<WaitReason>) -> CmDraft {
    let mut d = CmDraft::new(1);
    d.apply_analyst(&AnalystOp::Write {
        tldr: tldr("Drafts in SQLite."),
        blocks: vec![
            text("goal", Section::Goal, "Keep Drafts.", &[]),
            decision("store", waits),
            text("p1", Section::WhatWeDo, "A table per Draft.", &["store"]),
        ],
    })
    .unwrap();
    d
}

pub fn wire_json(d: &CmDraft) -> serde_json::Value {
    serde_json::to_value(d.to_wire().unwrap()).unwrap()
}

pub fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}
