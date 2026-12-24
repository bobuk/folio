//! The compatibility suite (SPEC §6): CM's Draft JSON goes through folio-core and back
//! with the same JSON and the same readiness; a stored op log replays to the same Draft.

mod common;

use common::*;
use folio_cm::CmDraft;
use folio_cm::replay::replay;
use folio_cm::wire::*;
use folio_core::{Kind, MessageKind, Op, Policy, apply};
use proptest::prelude::*;
use rstest::rstest;
use serde_json::Value;

/// CM's JSON → folio → CM's JSON, compared as text (field order too).
fn round_trip(json: &str) -> (String, String, CmDraft) {
    let original: Value = serde_json::from_str(json).unwrap();
    let wire: Draft = serde_json::from_str(json).unwrap();
    let want = reference_readiness(&wire);
    let d = CmDraft::from_wire(wire).unwrap();
    assert_eq!(d.readiness(), want, "readiness as CM computes it");
    let back = serde_json::to_string(&d.to_wire().unwrap()).unwrap();
    (serde_json::to_string(&original).unwrap(), back, d)
}

#[rstest]
#[case("draft_tests__draft.json")]
#[case("driver__comment_prompt.json")]
fn cms_snapshot_drafts_go_through_folio_and_back(#[case] name: &str) {
    let (want, got, d) = round_trip(&fixture(name));
    assert_eq!(got, want);
    let stored = serde_json::to_string(&d).unwrap();
    let again: CmDraft = serde_json::from_str(&stored).unwrap();
    assert_eq!(again, d, "CM's new storage (CmDraft) reads back");
}

#[test]
fn a_comment_becomes_a_thread_with_ids_and_reply_links() {
    let (_, _, d) = round_trip(&fixture("driver__comment_prompt.json"));
    let t = &d.document.threads[0];
    assert_eq!(t.id.as_str(), "t0001");
    assert_eq!(t.messages[0].id.to_string(), "t0001.1");
    assert!(d.document.open_threads().next().is_some());
    assert_eq!(d.readiness().open_comments, [1]);
}

/// CM's comments know only questions: they keep no kind in CM's JSON, are never inherited work,
/// and an instruction is refused, not lost.
#[test]
fn a_comment_is_a_question_and_an_instruction_has_no_form_in_cm() {
    let (_, _, mut d) = round_trip(&fixture("driver__comment_prompt.json"));
    assert_eq!(d.document.threads[0].messages[0].kind, Some(MessageKind::Question));
    let outcome = d.document.outcome();
    assert!(outcome.instructions.is_empty() && outcome.inherited.is_empty());
    let given = Op::person(Kind::SetKind {
        message: d.document.threads[0].messages[0].id.clone(),
        kind: MessageKind::Instruction,
    });
    d.document = apply(&d.document, given, &Policy::cm()).unwrap().document;
    let e = d.to_wire().unwrap_err().to_string();
    assert!(e.contains("instruction t0001.1"), "{e}");
}

fn scenario() -> Vec<(DraftOp, i64)> {
    let ops = vec![
        DraftOp::Analyst(AnalystOp::Write {
            tldr: tldr("Drafts in SQLite."),
            blocks: vec![
                text("goal", Section::Goal, "Keep Drafts.", &[]),
                decision("store", Some(WaitReason::Scope)),
                text("p1", Section::WhatWeDo, "A table per Draft.", &["store"]),
            ],
        }),
        DraftOp::Person(PersonOp::Comment {
            block: "goal".into(),
            start: 5,
            end: 11,
            text: "Which?".into(),
        }),
        DraftOp::Analyst(AnalystOp::Answer {
            comment: 1,
            text: "All.".into(),
        }),
        DraftOp::Person(PersonOp::Pick {
            block: "store".into(),
            option: 1,
        }),
        DraftOp::Analyst(AnalystOp::Revise {
            block: "p1".into(),
            base: 1,
            content: BlockContent::Text {
                text: "A file per Draft.".into(),
            },
            depends_on: None,
        }),
        DraftOp::Person(PersonOp::Seen { blocks: vec![] }),
        DraftOp::Daemon { step: "accept".into() },
        DraftOp::Daemon { step: "back".into() },
        DraftOp::Daemon { step: "repair".into() },
    ];
    ops.into_iter().zip(10..).collect()
}

#[test]
fn a_stored_op_log_replays_to_the_same_draft() {
    // The log as cm-store keeps it: one JSON per op.
    let log: Vec<(DraftOp, i64)> = scenario()
        .into_iter()
        .map(|(op, at)| (serde_json::from_str(&serde_json::to_string(&op).unwrap()).unwrap(), at))
        .collect();
    let d = replay(1, log).unwrap();
    assert_eq!(d.document.revision, 9);
    assert!(d.accepted());
    assert_eq!(d.block_text("p1").unwrap(), "A file per Draft.");
    insta::assert_json_snapshot!("replayed", d.to_wire().unwrap());
}

#[test]
fn a_replay_that_goes_another_way_is_reported() {
    let mut log = scenario();
    log.truncate(4);
    log.push((
        DraftOp::Daemon {
            step: "auto_accept".into(),
        },
        99,
    ));
    assert!(
        replay::<Value>(1, log).is_err(),
        "a Draft that waited for the person never auto-accepts"
    );
}

fn author() -> impl Strategy<Value = DraftAuthor> {
    prop_oneof![
        Just(DraftAuthor::Person),
        Just(DraftAuthor::Analyst),
        Just(DraftAuthor::Daemon)
    ]
}

fn content() -> impl Strategy<Value = BlockContent> {
    let waits = prop_oneof![
        Just(None),
        Just(Some(WaitReason::Irreversible)),
        Just(Some(WaitReason::Scope)),
        Just(Some(WaitReason::NoRecommendation)),
    ];
    let decision = (
        "[a-zа-я ?]{0,12}",
        prop::collection::vec(("[a-z]{1,3}", "[a-z .]{0,10}"), 2..=6),
        prop::option::of(0usize..6),
        prop::option::of("[a-z ]{0,8}"),
        prop::option::of(0usize..6),
        author(),
        waits,
        any::<bool>(),
    )
        .prop_map(
            |(question, options, chosen, own, recommended, decided_by, waits, product)| {
                BlockContent::Decision(Decision {
                    question,
                    options: options
                        .into_iter()
                        .map(|(label, text)| DraftOption { label, text })
                        .collect(),
                    chosen,
                    own,
                    recommended,
                    reason: "why".into(),
                    decided_by,
                    waits,
                    product,
                })
            },
        );
    prop_oneof![
        "[a-zа-я «».\n]{0,30}".prop_map(|text| BlockContent::Text { text }),
        decision
    ]
}

fn draft() -> impl Strategy<Value = Draft> {
    let section = prop_oneof![
        Just(Section::Goal),
        Just(Section::WhatWeDo),
        Just(Section::Bounds),
        Just(Section::HowToCheck),
        Just(Section::FindingOut),
    ];
    let block = (
        section,
        1u32..9,
        author(),
        any::<bool>(),
        any::<bool>(),
        content(),
        prop::option::of(0usize..4),
    );
    let comment = (1u32..2000, prop::collection::vec((author(), "[a-z ?]{0,8}"), 1..4));
    let state = prop_oneof![
        Just(DraftState::Open),
        (0i64..1_000, any::<bool>(), prop::option::of(0i64..2_000))
            .prop_map(|(at, auto, undo_until)| DraftState::Accepted { at, auto, undo_until }),
    ];
    (
        1u64..500,
        0u64..100,
        prop::collection::vec(block, 0..6),
        prop::collection::vec(comment, 0..3),
        state,
        prop::option::of("[a-z]{0,5}"),
    )
        .prop_map(|(request, version, blocks, comments, state, risk)| {
            let ids: Vec<String> = (0..blocks.len()).map(|i| format!("p{i}")).collect();
            let blocks = blocks
                .into_iter()
                .enumerate()
                .map(|(i, (section, version, author, rewrite, seen, content, dep))| Block {
                    id: ids[i].clone(),
                    section,
                    version,
                    author,
                    depends_on: dep
                        .filter(|&d| d < ids.len())
                        .map(|d| ids[d].clone())
                        .into_iter()
                        .collect(),
                    rewrite,
                    seen,
                    content,
                })
                .collect::<Vec<_>>();
            let mut used = std::collections::BTreeSet::new();
            let comments = comments
                .into_iter()
                .filter(|(id, _)| used.insert(*id) && !ids.is_empty())
                .map(|(id, msgs)| Comment {
                    id,
                    anchor: Anchor {
                        block: ids[0].clone(),
                        start: 0,
                        end: 1,
                        quote: "x".into(),
                    },
                    thread: msgs
                        .into_iter()
                        .map(|(author, text)| Message { author, text })
                        .collect(),
                })
                .collect();
            Draft {
                request,
                version,
                tldr: Tldr {
                    decided: "d".into(),
                    from_you: None,
                    risk,
                },
                blocks,
                comments,
                state,
                plan: None,
            }
        })
}

proptest! {
    /// Any Draft CM can store goes through folio-core and back with the same JSON and
    /// the same readiness.
    #[test]
    fn any_cm_draft_goes_through_folio_and_back(d in draft()) {
        let json = serde_json::to_string(&d).unwrap();
        let (want, got, _) = round_trip(&json);
        prop_assert_eq!(got, want);
    }
}
