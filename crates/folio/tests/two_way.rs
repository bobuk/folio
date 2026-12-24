//! SPEC §6, the first slice: one scenario run both ways — on a Markdown file through the file
//! host, and on CM's Draft through folio-cm with its wire JSON — a question, an answer, a
//! pick, a rewrite of the dependent block, Accept (Done). After every step the two
//! documents are equal, with what only one host keeps masked: the revision, `seen`, the
//! title, an anchor's context (CM's JSON has none).

use std::path::Path;

use folio::host;
use folio_cm::CmDraft;
use folio_cm::convert;
use folio_cm::wire::*;
use folio_core::markdown::canonical;
use folio_core::{CharRange, Document, Kind, MessageId, MessageKind, NewBlock, Op, ThreadId};

fn masked(d: &Document) -> Document {
    let mut d = canonical(d);
    d.meta.title = None;
    d.meta.extra.clear();
    for t in &mut d.threads {
        t.anchor.prefix.clear();
        t.anchor.suffix.clear();
    }
    d
}

/// CM's side: the op, then a trip through CM's stored JSON.
fn cm_step(cm: &mut CmDraft, step: impl FnOnce(&mut CmDraft)) {
    step(cm);
    let json = serde_json::to_string(&cm.to_wire().unwrap()).unwrap();
    let back: Draft = serde_json::from_str(&json).unwrap();
    let plan = cm.plan.clone();
    *cm = CmDraft::from_wire(back).unwrap();
    cm.plan = plan;
}

fn md_step(file: &Path, op: Op) -> Document {
    host::apply(file, op, 1_000).unwrap();
    host::read(file).unwrap().doc
}

fn new_block(b: &folio_cm::wire::NewBlock) -> NewBlock {
    NewBlock {
        id: b.id.clone(),
        section: Some(convert::section(b.section)),
        heading: None,
        attrs: Default::default(),
        depends_on: b.depends_on.clone(),
        content: convert::content(&b.content),
    }
}

fn blocks() -> Vec<folio_cm::wire::NewBlock> {
    let text = |id: &str, section, words: &str, deps: &[&str]| folio_cm::wire::NewBlock {
        id: id.into(),
        section,
        depends_on: deps.iter().map(|d| d.to_string()).collect(),
        content: BlockContent::Text { text: words.into() },
    };
    vec![
        text("goal", Section::Goal, "Keep Drafts with their talk.", &[]),
        folio_cm::wire::NewBlock {
            id: "store".into(),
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
                waits: Some(WaitReason::Scope),
                product: true,
            }),
        },
        text("p1", Section::WhatWeDo, "A table per Draft.", &["store"]),
    ]
}

#[test]
fn one_scenario_gives_the_same_document_on_a_file_and_in_cm() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("draft.md");
    std::fs::write(&file, "---\nfolio: 1\nstate: open\n---\n").unwrap();
    let mut cm: CmDraft = CmDraft::new(7);
    let same = |md: &Document, cm: &CmDraft, step: &str| {
        assert_eq!(
            masked(md),
            masked(&cm.document),
            "after {step}\n{}",
            std::fs::read_to_string(&file).unwrap()
        );
    };

    // The agent writes the Draft.
    let tldr = folio_cm::wire::Tldr {
        decided: "Drafts in SQLite.".into(),
        from_you: Some("where they live".into()),
        risk: None,
    };
    cm_step(&mut cm, |c| {
        c.apply_analyst(&AnalystOp::Write {
            tldr: tldr.clone(),
            blocks: blocks(),
        })
        .unwrap()
    });
    let md = md_step(
        &file,
        Op::agent(Kind::Write {
            tldr: convert::tldr(&tldr),
            blocks: blocks().iter().map(new_block).collect(),
        }),
    );
    same(&md, &cm, "write");
    assert!(cm.waits_for_person());

    // The person asks about «Drafts».
    cm_step(&mut cm, |c| {
        c.apply_person(&PersonOp::Comment {
            block: "goal".into(),
            start: 5,
            end: 11,
            text: "Which ones?".into(),
        })
        .unwrap()
    });
    let md = md_step(
        &file,
        Op::person(Kind::Ask {
            thread: None,
            block: "goal".into(),
            range: Some(CharRange { start: 5, end: 11 }),
            text: "Which ones?".into(),
            kind: MessageKind::Question,
        }),
    );
    same(&md, &cm, "the question");
    assert_eq!(host::pending(&file).unwrap().len(), 1);

    // The agent answers it.
    cm_step(&mut cm, |c| {
        c.apply_analyst(&AnalystOp::Answer {
            comment: 1,
            text: "Every Draft of a Request.".into(),
        })
        .unwrap()
    });
    let t = ThreadId::from_number(1).unwrap();
    let md = md_step(
        &file,
        Op::agent(Kind::Answer {
            thread: t.clone(),
            to: Some(MessageId::new(t, 1)),
            text: "Every Draft of a Request.".into(),
        }),
    );
    same(&md, &cm, "the answer");
    assert!(host::pending(&file).unwrap().is_empty());

    // The person picks files: the dependent block must be rewritten.
    cm_step(&mut cm, |c| {
        c.apply_person(&PersonOp::Pick {
            block: "store".into(),
            option: 1,
        })
        .unwrap()
    });
    let md = md_step(
        &file,
        Op::person(Kind::Pick {
            block: "store".into(),
            option: 1,
            base: None,
        }),
    );
    same(&md, &cm, "the pick");
    assert_eq!(cm.readiness().rewriting, ["p1"]);
    assert!(md.block("p1").unwrap().rewrite);

    // The agent rewrites it.
    let words = "A file per Draft, next to the code.";
    let base = cm.block_version("p1");
    cm_step(&mut cm, |c| {
        c.apply_analyst(&AnalystOp::Revise {
            block: "p1".into(),
            base,
            content: BlockContent::Text { text: words.into() },
            depends_on: None,
        })
        .unwrap()
    });
    let md = md_step(
        &file,
        Op::agent(Kind::Revise {
            block: "p1".into(),
            base: md.block("p1").unwrap().content_version(),
            content: folio_core::Content::Text { text: words.into() },
            depends_on: None,
            heading: None,
        }),
    );
    same(&md, &cm, "the rewrite");
    assert!(cm.readiness().ready());

    // Accept (CM) is Done (the file).
    cm_step(&mut cm, |c| c.accept(1_000).unwrap());
    let md = md_step(&file, Op::person(Kind::Done { at: 1_000 }));
    same(&md, &cm, "accept");
    assert_eq!(md.outcome().decisions, cm.document.outcome().decisions);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("state: done\n") && text.contains("done_at: 1000\n"),
        "{text}"
    );
}
