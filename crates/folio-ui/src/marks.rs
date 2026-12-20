//! Marks on the margin (SPEC §7): blocks changed since the person saw them (the model's `seen`)
//! and answers the person has not looked at in this window (the last word of an open thread).

use folio_core::{Author, Kind, MessageId, Thread, ThreadId};

use crate::win::Window;

impl Window {
    /// Marks a block seen and its answers looked at.
    pub fn look_block(&mut self, block: &str) {
        let ids: Vec<ThreadId> = self
            .snap
            .document
            .threads
            .iter()
            .filter(|t| t.block() == block)
            .map(|t| t.id.clone())
            .collect();
        ids.iter().for_each(|t| self.look_thread(t));
        if self.snap.document.block(block).is_some_and(|b| !b.seen) {
            self.op(
                Kind::Seen {
                    blocks: vec![block.to_owned()],
                },
                None,
            );
        }
    }

    pub fn look_all(&mut self) {
        let all: Vec<MessageId> = self.answers().collect();
        self.looked.extend(all);
        self.op(Kind::Seen { blocks: Vec::new() }, None);
    }

    pub(crate) fn look_thread(&mut self, id: &ThreadId) {
        if let Some(t) = self.snap.document.thread(id) {
            self.looked.extend(t.messages.iter().map(|m| m.id.clone()));
        }
    }

    /// The agent's answers that are the last word of an open thread.
    fn answers(&self) -> impl Iterator<Item = MessageId> + '_ {
        self.snap
            .document
            .threads
            .iter()
            .filter(|t| !t.closed())
            .filter_map(|t| t.messages.last())
            .filter(|m| m.author != Author::Person)
            .map(|m| m.id.clone())
    }

    /// The thread ends with an answer the person has not looked at.
    pub fn fresh(&self, t: &Thread) -> bool {
        !t.closed()
            && t.messages
                .last()
                .is_some_and(|m| m.author != Author::Person && !self.looked.contains(&m.id))
    }

    /// How many marks the margin has: changed blocks and fresh answers.
    pub fn unlooked(&self) -> usize {
        let doc = &self.snap.document;
        doc.blocks.iter().filter(|b| !b.seen).count() + doc.threads.iter().filter(|t| self.fresh(t)).count()
    }
}
