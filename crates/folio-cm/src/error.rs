//! CM's refusals: the rule names and messages cm-model gives (`DraftError::rule`).

use folio_core::{Error, Thing};

/// A refused Draft op, as CM names it on every surface.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct CmError {
    pub rule: String,
    pub message: String,
}

impl CmError {
    pub fn new(rule: &str, message: impl Into<String>) -> CmError {
        CmError {
            rule: rule.to_string(),
            message: message.into(),
        }
    }

    pub fn rule(&self) -> &str {
        &self.rule
    }

    pub(crate) fn accepted() -> CmError {
        CmError::new(
            "draft.accepted",
            "the Draft is accepted; turn it back into a Draft first",
        )
    }

    pub(crate) fn no_comment(n: u32) -> CmError {
        CmError::new("draft.no_comment", format!("comment {n} does not exist"))
    }
}

impl From<Error> for CmError {
    fn from(e: Error) -> CmError {
        match &e {
            Error::NotFound {
                what: Thing::Thread,
                id,
            } => {
                let n = id.parse::<folio_core::ThreadId>().map(|t| t.number()).unwrap_or(0);
                CmError::no_comment(n)
            }
            Error::NotFound { id, .. } => CmError::new("draft.no_block", format!("block {id} does not exist")),
            Error::Stale { id, current, .. } => CmError::new(
                "draft.stale",
                format!("block {id} moved on to version {current}; redo on the new text"),
            ),
            Error::Refused { rule, message } | Error::Invalid { rule, message } => match *rule {
                "done" => CmError::accepted(),
                "done.already" => CmError::new("draft.accepted", "the Draft is already accepted"),
                "open" => CmError::new("draft.open", "the Draft is not accepted"),
                "write.touched" => CmError::new(
                    "draft.write.touched",
                    "the person has changed the Draft; revise its blocks instead",
                ),
                "ask.range" => CmError::new("draft.comment.range", message.clone()),
                rule => CmError::new(&format!("draft.{rule}"), message.clone()),
            },
        }
    }
}
