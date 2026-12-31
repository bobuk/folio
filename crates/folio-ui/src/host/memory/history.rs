//! What a test gives and asks about the history of blocks.

use std::collections::BTreeMap;

use folio_core::{BlockHistory, Error, Kept, Kind, Op, Preview, Reaction, Revert, Stopped, preview};

use super::{Inner, MemoryHost};

/// The history of a host in memory: what the test gave, and what the window asked.
#[derive(Default)]
pub(super) struct History {
    pub versions: BTreeMap<String, BlockHistory>,
    pub reactions: Vec<Reaction>,
    pub kept: Vec<Kept>,
    pub unsaved: Option<String>,
    pub previews: Vec<Revert>,
    pub reverts: Vec<(Revert, Preview)>,
}

impl Inner {
    /// The op of `r` and what it would do now.
    pub(super) fn plan(&self, r: &Revert) -> Result<(Op, Preview), Stopped> {
        let doc = &self.doc;
        let refused = |message: &str| {
            Stopped::Refused(Error::Refused {
                rule: "history",
                message: message.into(),
            })
        };
        let h = self
            .history
            .as_ref()
            .ok_or_else(|| refused("this host keeps no history"))?;
        let kind = match r {
            Revert::Restore { block, version } => {
                let all = h.versions.get(block).into_iter().flat_map(|h| &h.versions);
                let words = all.into_iter().find(|v| v.id == *version).and_then(|v| v.words.clone());
                let at = doc.block(block).map(|b| b.content_version());
                let (Some(words), Some(base)) = (words, at) else {
                    return Err(Stopped::Refused(Error::Refused {
                        rule: "restore.gone",
                        message: "the version is not kept any more".into(),
                    }));
                };
                Kind::Restore {
                    block: block.clone(),
                    base,
                    words,
                    version: *version,
                    stale: Vec::new(),
                }
            }
            Revert::Undo(a) => Kind::Undo {
                action: a.clone(),
                settled: a.settles(doc),
            },
        };
        let op = Op::person(kind);
        let mut p = preview(doc, op.clone(), &self.policy).map_err(|e| Stopped::by(e, r, doc))?;
        if matches!(r, Revert::Undo(_)) {
            (p.reactions, p.kept) = (h.reactions.clone(), h.kept.clone());
        }
        Ok((op, p))
    }
}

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
