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

/// CM's snapshot Draft with a question on its decision, by words of the answer or of a part.
fn asked_on_a_decision(part: Option<folio_core::PartKind>) -> (CmDraft, String) {
    use folio_core::{CharRange, Kind, Op, PartRange, Policy, apply};
    let mut d = CmDraft::from_wire(serde_json::from_str(&fixture("draft_tests__draft.json")).unwrap()).unwrap();
    let (block, decision) = d
        .document
        .blocks
        .iter()
        .find_map(|b| Some((b.id.clone(), b.content.decision()?.clone())))
        .expect("the snapshot has a decision");
    let own = Op::person(Kind::Own {
        block: block.clone(),
        text: "In git.".into(),
        base: None,
    });
    d.document = apply(&d.document, own, &Policy::cm()).unwrap().document;
    let decision = folio_core::Decision {
        own: Some("In git.".into()),
        ..decision
    };
    let range = CharRange { start: 0, end: 1 };
    let kind = match part {
        None => Kind::Ask {
            thread: None,
            block: block.clone(),
            range: Some(range),
            text: "why?".into(),
            kind: Default::default(),
        },
        Some(part) => Kind::AskPart {
            thread: None,
            block: block.clone(),
            words: match part.of_option() {
                true => PartRange::of_option(&decision, part, 1, range),
                false => PartRange::new(&decision, part, range),
            }
            .unwrap(),
            text: "why?".into(),
            kind: Default::default(),
        },
    };
    let policy = Policy::cm();
    d.document = apply(&d.document, Op::person(kind), &policy).unwrap().document;
    (d, block)
}

#[test]
fn a_question_on_the_words_of_an_answer_is_a_cm_comment_as_before() {
    let (d, block) = asked_on_a_decision(None);
    let wire = d.to_wire().unwrap();
    let c = wire.comments.last().unwrap();
    assert_eq!(
        (c.anchor.block.as_str(), c.anchor.quote.as_str()),
        (block.as_str(), "I")
    );
}

#[rstest]
#[case(folio_core::PartKind::Question)]
#[case(folio_core::PartKind::OptionLabel)]
#[case(folio_core::PartKind::OptionText)]
#[case(folio_core::PartKind::Own)]
#[case(folio_core::PartKind::Reason)]
fn decision_part_anchors_are_refused_without_loss(#[case] part: folio_core::PartKind) {
    let (mut d, _) = asked_on_a_decision(Some(part));
    let refused = d.to_wire().unwrap_err().to_string();
    assert!(refused.contains(part.name()), "{refused}");
    // CM's own storage keeps the part, and the refusal changed nothing.
    let stored = serde_json::to_string(&d).unwrap();
    assert_eq!(serde_json::from_str::<CmDraft>(&stored).unwrap(), d);
    d.document.threads.pop();
    let json = serde_json::to_string(&d.to_wire().unwrap()).unwrap();
    assert!(!json.contains("o0001"), "an option id has no place in CM's JSON");
}

#[test]
fn an_option_id_changes_neither_readiness_nor_the_words_cm_stores() {
    let (d, block) = asked_on_a_decision(Some(folio_core::PartKind::OptionText));
    let mut plain = d.clone();
    plain.document.threads.pop();
    let with_id = plain.clone();
    let b = plain.document.blocks.iter_mut().find(|b| b.id == block).unwrap();
    let folio_core::Content::Decision(x) = &mut b.content else {
        panic!("a decision")
    };
    assert!(x.options.iter_mut().any(|o| o.id.take().is_some()));
    assert_eq!(with_id.readiness(), plain.readiness());
    let json = |d: &CmDraft| serde_json::to_string(&d.to_wire().unwrap()).unwrap();
    assert_eq!(json(&with_id), json(&plain));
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

/// The log of an accepted Draft that CM once turned back by `step`, accepted again after it.
fn returned(auto: bool, step: &str) -> Vec<(DraftOp, i64)> {
    let daemon = |step: &str| DraftOp::Daemon { step: step.into() };
    let accept = if auto { "auto_accept" } else { "accept" };
    let blocks = vec![text("goal", Section::Goal, "Keep Drafts.", &[])];
    let write = AnalystOp::Write {
        tldr: tldr("Drafts."),
        blocks,
    };
    let edit = PersonOp::Edit {
        block: "goal".into(),
        text: "Keep every Draft.".into(),
    };
    let ops = [
        DraftOp::Analyst(write),
        daemon(accept),
        daemon(step),
        DraftOp::Person(edit),
        daemon(accept),
    ];
    // Far apart: the time of an old step decides nothing any more.
    ops.into_iter().zip((0..).map(|n| 100 + n * 1_000_000)).collect()
}

#[rstest]
#[case::undo_of_an_auto_accept(true, "undo")]
#[case::back_from_an_auto_accept(true, "back")]
#[case::back_from_the_persons_accept(false, "back")]
fn an_old_return_in_a_log_replays_at_any_time_and_leaves_no_deadline(#[case] auto: bool, #[case] step: &str) {
    let mut log = returned(auto, step);
    let last = log.pop().unwrap();
    let open = replay(1, log.clone()).unwrap();
    assert_eq!((open.accepted(), open.lifecycle), (false, Default::default()));
    log.push(last);
    let d = replay(1, log).unwrap();
    assert_eq!(d.block_text("goal").unwrap(), "Keep every Draft.");
    assert_eq!(
        wire_json(&d)["state"],
        serde_json::json!({"state": "accepted", "at": 4_000_100, "auto": auto, "undo_until": null})
    );
}

#[rstest]
#[case::the_person_accepted(returned(false, "undo"))]
#[case::nothing_was_accepted(returned(true, "undo").into_iter().filter(|(op, _)| !matches!(op, DraftOp::Daemon { step } if step == "auto_accept")).collect())]
fn an_undo_of_what_was_no_auto_accept_does_not_replay(#[case] log: Vec<(DraftOp, i64)>) {
    assert!(replay::<Value>(1, log).is_err());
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
                done_history: None,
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
