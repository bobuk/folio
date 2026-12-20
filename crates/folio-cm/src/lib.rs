//! CM's Draft on folio-core (SPEC §6). CM stores `CmDraft { request, document, plan,
//! lifecycle, block_versions }`; its op kinds map one to one onto folio-core's ops, and
//! what is CM's own (the Request, the planned Ticket, auto-accept with Undo, Tickets)
//! stays here, beside the document.
//!
//! - [`wire`]: CM's Draft JSON as cm-model writes it today.
//! - [`convert`]: that JSON ↔ a folio [`Document`](folio_core::Document), losslessly.
//! - [`CmDraft`]: the Draft with CM's operations, Accept, Undo and the Spec.
//! - [`replay`]: a stored op log played through folio-core.

pub mod convert;
mod draft;
mod error;
pub mod replay;
mod spec;
pub mod wire;

use std::collections::BTreeMap;

use folio_core::{Document, Policy};
use serde::{Deserialize, Serialize};

pub use convert::ConvertError;
pub use error::CmError;

/// The rules of a CM Draft.
pub const POLICY: Policy = Policy::cm();

/// The Undo window after an auto-accept, in seconds (CM decision 166).
pub const UNDO_SECONDS: i64 = 600;

/// The one Ticket a Draft keeps for its Accept (CM's TicketPlan).
pub trait KeptPlan {
    /// One Ticket that is not large.
    fn fits_draft(&self) -> bool;
}

/// CM's TicketPlan read as JSON: `{"tickets": [{"size": …}, …]}`.
impl KeptPlan for serde_json::Value {
    fn fits_draft(&self) -> bool {
        match self.get("tickets").and_then(|t| t.as_array()) {
            Some(t) => t.len() == 1 && t[0].get("size").and_then(|s| s.as_str()) != Some("large"),
            None => false,
        }
    }
}

/// How an accepted Draft was accepted; meaningful while the document is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Lifecycle {
    /// Accepted by itself (no decision ever needed the person).
    pub auto: bool,
    /// The end of the Undo window of an auto-accept.
    pub undo_until: Option<i64>,
}

/// The Draft of one CM Request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CmDraft<P = serde_json::Value> {
    pub request: u64,
    pub document: Document,
    #[serde(default = "no_plan", skip_serializing_if = "Option::is_none")]
    pub plan: Option<P>,
    #[serde(default)]
    pub lifecycle: Lifecycle,
    /// CM's block versions: each grows by one with every change of its block, and the
    /// Analyst's `revise` names one as its base.
    #[serde(default)]
    pub block_versions: BTreeMap<String, u32>,
}

fn no_plan<P>() -> Option<P> {
    None
}

impl<P> CmDraft<P> {
    /// An empty Draft, before the Analyst writes it.
    pub fn new(request: u64) -> CmDraft<P> {
        CmDraft {
            request,
            document: Document::default(),
            plan: None,
            lifecycle: Lifecycle::default(),
            block_versions: BTreeMap::new(),
        }
    }

    pub fn accepted(&self) -> bool {
        self.document.done()
    }

    pub fn block_version(&self, id: &str) -> u32 {
        self.block_versions.get(id).copied().unwrap_or(1)
    }
}
