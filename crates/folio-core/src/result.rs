//! The outcome the agent gets at Done (SPEC intro, §1): chosen options, accepted and
//! rejected suggestions, open threads, and the text. CM builds its Spec from it.

use serde::{Deserialize, Serialize};

use crate::model::{Author, DocState, Document, Section, SuggestionId, SuggestionStatus, ThreadId, Tldr};

/// What a decision came to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Choice {
    /// The option with this index and label.
    Option { index: usize, label: String },
    /// The person's own answer.
    Own,
    /// Nothing is chosen.
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionOutcome {
    pub block: String,
    pub question: String,
    pub choice: Choice,
    /// The words the choice puts into the text.
    pub answer: String,
    pub decided_by: Author,
    pub product: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockOutcome {
    pub id: String,
    pub section: Option<Section>,
    pub heading: Option<String>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuggestionOutcome {
    pub id: SuggestionId,
    pub thread: ThreadId,
    pub block: String,
    pub text: String,
    pub status: SuggestionStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadOutcome {
    pub id: ThreadId,
    pub block: String,
    pub quote: String,
    /// The question that waits for an answer.
    pub question: String,
}

/// The immutable outcome of a document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub revision: u64,
    pub title: Option<String>,
    pub state: DocState,
    pub done_at: Option<i64>,
    pub tldr: Tldr,
    pub blocks: Vec<BlockOutcome>,
    pub decisions: Vec<DecisionOutcome>,
    /// Every suggestion with its status.
    pub suggestions: Vec<SuggestionOutcome>,
    /// Threads that still wait for an answer.
    pub open_threads: Vec<ThreadOutcome>,
}

impl Outcome {
    pub fn of(doc: &Document) -> Outcome {
        let decisions = doc
            .blocks
            .iter()
            .filter_map(|b| {
                let d = b.content.decision()?;
                let choice = match (&d.own, d.chosen.and_then(|i| d.options.get(i).map(|o| (i, o)))) {
                    (Some(_), _) => Choice::Own,
                    (None, Some((index, o))) => Choice::Option {
                        index,
                        label: o.label.clone(),
                    },
                    (None, None) => Choice::None,
                };
                Some(DecisionOutcome {
                    block: b.id.clone(),
                    question: d.question.clone(),
                    choice,
                    answer: d.text(),
                    decided_by: d.decided_by,
                    product: d.product,
                })
            })
            .collect();
        let suggestions = doc
            .threads
            .iter()
            .flat_map(|t| {
                t.suggestions.iter().map(|s| SuggestionOutcome {
                    id: s.id.clone(),
                    thread: t.id.clone(),
                    block: t.block().to_string(),
                    text: s.text.clone(),
                    status: s.status,
                })
            })
            .collect();
        let open_threads = doc
            .open_threads()
            .map(|t| ThreadOutcome {
                id: t.id.clone(),
                block: t.block().to_string(),
                quote: t.anchor.quote.clone(),
                question: t.messages.last().map(|m| m.text.clone()).unwrap_or_default(),
            })
            .collect();
        Outcome {
            revision: doc.revision,
            title: doc.meta.title.clone(),
            state: doc.meta.state,
            done_at: doc.meta.done_at,
            tldr: doc.tldr.clone(),
            blocks: doc
                .blocks
                .iter()
                .map(|b| BlockOutcome {
                    id: b.id.clone(),
                    section: b.section,
                    heading: b.heading.clone(),
                    text: b.text(),
                })
                .collect(),
            decisions,
            suggestions,
            open_threads,
        }
    }
}

impl Document {
    pub fn outcome(&self) -> Outcome {
        Outcome::of(self)
    }
}
