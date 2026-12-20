//! What still holds a document from Done (standalone) or Accept (CM) (SPEC §2).

use serde::{Deserialize, Serialize};

use crate::model::{Document, ThreadId};
use crate::policy::Policy;

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Readiness {
    /// Decisions that wait for the person, or have nothing chosen.
    pub waiting: Vec<String>,
    /// Blocks the agent must rewrite.
    pub rewriting: Vec<String>,
    /// Threads that wait for an answer, when the policy says they hold.
    pub open_threads: Vec<ThreadId>,
    /// The document has no block yet.
    pub empty: bool,
}

impl Readiness {
    pub fn of(doc: &Document, policy: &Policy) -> Readiness {
        Readiness {
            waiting: doc
                .blocks
                .iter()
                .filter(|b| b.content.decision().is_some_and(|d| d.holds()))
                .map(|b| b.id.clone())
                .collect(),
            rewriting: doc.blocks.iter().filter(|b| b.rewrite).map(|b| b.id.clone()).collect(),
            open_threads: if policy.open_threads_hold {
                doc.open_threads().map(|t| t.id.clone()).collect()
            } else {
                Vec::new()
            },
            empty: doc.blocks.is_empty(),
        }
    }

    pub fn ready(&self) -> bool {
        self.waiting.is_empty() && self.rewriting.is_empty() && self.open_threads.is_empty() && !self.empty
    }

    /// One line for a refusal.
    pub fn describe(&self) -> String {
        let ids = |v: &[String]| v.join(", ");
        let threads: Vec<String> = self.open_threads.iter().map(ToString::to_string).collect();
        let mut parts = Vec::new();
        if self.empty {
            parts.push("no blocks yet".to_string());
        }
        if !self.waiting.is_empty() {
            parts.push(format!("waiting decisions: {}", ids(&self.waiting)));
        }
        if !self.rewriting.is_empty() {
            parts.push(format!("blocks to rewrite: {}", ids(&self.rewriting)));
        }
        if !threads.is_empty() {
            parts.push(format!("open threads: {}", ids(&threads)));
        }
        parts.join("; ")
    }
}

impl Document {
    pub fn readiness(&self, policy: &Policy) -> Readiness {
        Readiness::of(self, policy)
    }
}
