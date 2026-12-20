//! Done and back (CM: Accept and Reopen; its Undo window and Tickets stay CM's).

use super::Changes;
use crate::error::{Error, Result};
use crate::model::DocState;
use crate::policy::Policy;
use crate::readiness::Readiness;

impl Changes {
    /// Done, only when nothing holds the document.
    pub(super) fn done(&mut self, at: i64, policy: &Policy) -> Result<()> {
        let r = Readiness::of(&self.document, policy);
        if !r.ready() {
            return Err(Error::refused("not_ready", format!("not ready: {}", r.describe())));
        }
        self.document.meta.state = DocState::Done;
        self.document.meta.done_at = Some(at);
        Ok(())
    }

    pub(super) fn reopen(&mut self) -> Result<()> {
        if !self.document.done() {
            return Err(Error::refused("open", "the document is not done"));
        }
        self.document.meta.state = DocState::Open;
        self.document.meta.done_at = None;
        Ok(())
    }
}
