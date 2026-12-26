//! A done document the person may still change (SPEC §7): only where the host says so
//! ([`crate::Host::edits_done`]). The document stays done, the window offers no way back to
//! work, and a window opened on it stays open. The host's rules decide what is taken.

use folio_core::DoneHistory;

use crate::win::Window;

impl Window {
    /// The document is done and its host lets the person change it.
    pub fn edits_done(&self) -> bool {
        self.snap.document.done() && self.host.edits_done()
    }

    /// The outcome at Done and the changes since, as the host keeps them ([`crate::Host::done_history`]);
    /// for a host's own [`crate::Parts`].
    pub fn done_history(&self) -> Option<DoneHistory> {
        self.host.done_history()
    }

    /// After a snapshot: a document that is open again may be finished in this window. One that
    /// could not be read says nothing about it.
    pub(crate) fn follow_done(&mut self) {
        self.was_done &= self.snap.document.done() || self.snap.failed();
    }

    /// The window of a review has nothing more to show: the document is done, and the person left
    /// the preview of the tasks or the host has none. One that was done before this window came
    /// was opened to be changed, where the host allows that.
    pub(crate) fn review_is_over(&self) -> bool {
        self.options.close_on_done
            && self.snap.document.done()
            && !(self.was_done && self.edits_done())
            && self.tasks.as_ref().is_none_or(|t| t.is_left())
    }
}
