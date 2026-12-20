//! Properties over random op sequences (ported from CM's draft_tests.rs).

mod common;

use common::*;
use folio_core::*;
use proptest::prelude::*;

#[derive(Clone, Debug)]
enum Step {
    Person(String),
    /// The agent read the block `lag` versions ago and revises on that version.
    Agent {
        lag: usize,
        words: String,
    },
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        "[a-z]{1,6}".prop_map(Step::Person),
        (0usize..3, "[A-Z]{1,6}").prop_map(|(lag, words)| Step::Agent { lag, words }),
    ]
}

proptest! {
    /// The person's ops always apply; the agent's apply exactly when their base is the
    /// current version; a refused op changes nothing; the text is the last applied change.
    #[test]
    fn the_person_always_wins_and_stale_agent_ops_are_refused(steps in prop::collection::vec(step(), 1..40)) {
        let policy = Policy::cm();
        let mut d = written(None, &policy);
        let mut seen = vec![version(&d, "p1")];
        let mut last = d.block("p1").unwrap().text();
        for s in steps {
            let now = version(&d, "p1");
            let revision = d.revision;
            match s {
                Step::Person(w) => {
                    d = ok(&d, edit("p1", &w), &policy);
                    last = w;
                }
                Step::Agent { lag, words } => {
                    let base = seen[seen.len().saturating_sub(1 + lag)];
                    let op = Op::agent(Kind::Revise {
                        block: "p1".into(), base,
                        content: Content::Text { text: words.clone() }, depends_on: None, heading: None,
                    });
                    match apply(&d, op, &policy) {
                        Ok(c) => {
                            prop_assert_eq!(base, now);
                            d = c.document;
                            last = words;
                        }
                        Err(e) => {
                            prop_assert_ne!(base, now);
                            prop_assert_eq!(e.rule(), "stale");
                        }
                    }
                }
            }
            prop_assert!(d.revision == revision || d.revision == revision + 1);
            let v = version(&d, "p1");
            if v != now { seen.push(v); }
            prop_assert_eq!(d.block("p1").unwrap().text(), last.clone());
        }
    }

    /// Any document reads back from its JSON as it was.
    #[test]
    fn a_document_round_trips_through_json(picks in prop::collection::vec(0usize..2, 0..5), words in "[a-zа-я ]{0,20}") {
        let policy = Policy::standalone();
        let mut d = written(Some(WaitReason::Scope), &policy);
        for p in picks {
            d = ok(&d, pick("store", p), &policy);
        }
        d = ok(&d, edit("goal", &words), &policy);
        let json = serde_json::to_string(&d).unwrap();
        prop_assert_eq!(serde_json::from_str::<Document>(&json).unwrap(), d);
    }
}
