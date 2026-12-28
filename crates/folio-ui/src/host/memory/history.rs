//! What a test gives and asks about the history of blocks.

use folio_core::{BlockHistory, Kept, Preview, Reaction, Revert};

use super::{History, MemoryHost};

impl MemoryHost {
    /// The host has the versions the test gives, and takes actions back ([`Host::history`]).
    pub fn with_history(self) -> MemoryHost {
        self.lock().history = Some(History::default());
        self
    }

    pub(super) fn with<T: Default>(&self, f: impl FnOnce(&mut History) -> T) -> T {
        self.change(|i| i.history.as_mut().map(f).unwrap_or_default())
    }

    /// The saved versions of `block`.
    pub fn set_history(&self, block: &str, history: BlockHistory) {
        self.with(|h| h.versions.insert(block.to_owned(), history));
    }

    /// What the agent did about every action from now on ([`Preview::reactions`]).
    pub fn react(&self, reactions: Vec<Reaction>, kept: Vec<Kept>) {
        self.with(|h| (h.reactions, h.kept) = (reactions, kept));
    }

    /// From now on the versions cannot be saved, for this reason.
    pub fn break_history(&self, why: Option<&str>) {
        self.with(|h| h.unsaved = why.map(str::to_owned));
    }

    /// The previews the window asked for, in order.
    pub fn previews(&self) -> Vec<Revert> {
        self.with_quiet(|h| h.previews.clone())
    }

    /// The restores and undos the person confirmed, with what they saw, in order.
    pub fn reverts(&self) -> Vec<(Revert, Preview)> {
        self.with_quiet(|h| h.reverts.clone())
    }

    pub(super) fn with_quiet<T: Default>(&self, f: impl FnOnce(&mut History) -> T) -> T {
        self.lock().history.as_mut().map(f).unwrap_or_default()
    }
}
