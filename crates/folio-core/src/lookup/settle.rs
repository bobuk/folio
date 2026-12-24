//! Writing down where the threads went: a host does it before it saves, so the next edit starts
//! from where the words are now.

use super::{Found, Target};
use crate::model::{Anchor, Document, Suggestion, SuggestionStatus, Thread};

impl Document {
    /// The anchor that names `t` exactly; `None` when its place is not there.
    pub fn anchor_at(&self, t: &Target) -> Option<Anchor> {
        let b = self.block(&t.block)?;
        let whole = Anchor {
            part: t.part.clone(),
            ..Anchor::whole(&t.block)
        };
        let text = b.anchored_text(&whole)?;
        match &t.part {
            Some(part) => Anchor::capture_part(&t.block, part.clone(), &text, t.start, t.end),
            None => Anchor::capture(&t.block, &text, t.start, t.end),
        }
    }

    /// Points every thread at the place its words are certainly at now, and says whether one
    /// changed. An uncertain thread keeps its anchor, so its words and its place stay as the
    /// person left them. Ids, messages and states do not change; a suggestion that was made for
    /// another block is out of date for good.
    pub fn settle_anchors(&mut self) -> bool {
        let moved: Vec<(usize, Anchor)> = self
            .threads
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let Found::At(place) = self.find(&t.anchor) else {
                    return None;
                };
                let anchor = self.anchor_at(&place).filter(|_| !place.exact)?;
                // Words that only the old context tells apart keep it.
                let again = self.find(&anchor);
                (again.block() == Some(&place.block) && again.target()?.range() == place.range()).then_some((i, anchor))
            })
            .collect();
        let any = !moved.is_empty();
        for (i, anchor) in moved {
            self.threads[i].move_to(anchor);
        }
        any
    }
}

impl Thread {
    /// Points the thread at `anchor`. In another block its suggestions are out of date for good,
    /// also when that block has the version they were made on.
    pub fn move_to(&mut self, anchor: Anchor) {
        if self.anchor.block != anchor.block {
            self.suggestions.iter_mut().for_each(Suggestion::expire);
        }
        self.anchor = anchor;
    }
}

impl Suggestion {
    /// An open suggestion becomes stale; a decided one stays.
    pub fn expire(&mut self) {
        if self.status == SuggestionStatus::Proposed {
            self.status = SuggestionStatus::Stale;
        }
    }
}
