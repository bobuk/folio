//! What holds Done (SPEC §7), in the order of the page: decisions that wait for the person, blocks
//! that must be rewritten and threads with no answer, as far as the host's policy says they hold
//! ([`crate::Snapshot::readiness`]). A blocker is named by its place, never by its number in the
//! list, so after a change it is the same one or it is gone.

use folio_core::{Document, Readiness, WaitReason};
use rune::Tx;

use crate::agent;
use crate::look::Look;
use crate::navigation::{Back, Notice};
use crate::places::{Target, entry_words, order, place_key};
use crate::win::Window;

/// The key of the words for why a decision waits.
pub(crate) fn reason_key(w: WaitReason) -> &'static str {
    match w {
        WaitReason::Irreversible => "waits_irreversible",
        WaitReason::Scope => "waits_scope",
        WaitReason::NoRecommendation => "waits_norec",
    }
}

/// The places that hold Done, from the top of the page. What has no place on it comes last. A
/// document with no block has none: [`Readiness::empty`] says so.
pub(crate) fn blockers(d: &Document, r: &Readiness) -> Vec<Target> {
    let waiting = r.waiting.iter().map(|b| Target::Decision(b.clone()));
    let rewriting = r.rewriting.iter().map(|b| Target::Block(b.clone()));
    let threads = r.open_threads.iter().map(|t| Target::Thread(t.clone()));
    let mut all: Vec<Target> = rewriting.chain(waiting).chain(threads).collect();
    let page = order(d);
    all.sort_by_key(|t| page.iter().position(|p| p == t).unwrap_or(usize::MAX));
    all
}

/// One row of the list: what holds Done, and why.
pub(crate) struct Row {
    pub target: Target,
    pub name: String,
    pub why: String,
    /// It waits for the agent, not for the person.
    pub agent: bool,
}

/// The key of a blocker's row.
pub(crate) fn row_key(d: &Document, t: &Target) -> String {
    format!("hold-{}", place_key(d, t))
}

pub(crate) fn rows(s: &Window, look: Look) -> Vec<Row> {
    let d = &s.snap.document;
    let row = |target: Target| {
        let (name, why, agent) = match &target {
            Target::Decision(id) | Target::Block(id) => {
                let b = d.block(id);
                let name = b.map_or_else(|| id.clone(), |b| entry_words(b, s.decision_parts()));
                if matches!(target, Target::Block(_)) {
                    (
                        name,
                        b.and_then(|b| agent::rewrite_key(s, b)).unwrap_or("rewrite_waits"),
                        true,
                    )
                } else {
                    let waits = b.and_then(|b| b.content.decision()).and_then(|dec| dec.waits);
                    (name, waits.map_or("waits_choice", reason_key), false)
                }
            }
            Target::Thread(id) => (thread_name(d, id), "waits_answer", true),
            other => (place_key(d, other), "waits", false),
        };
        let why = look.tr(why);
        Row {
            target,
            name,
            why,
            agent,
        }
    };
    blockers(d, &s.snap.readiness).into_iter().map(row).collect()
}

/// A thread as the person knows it: its quote, else its first words.
fn thread_name(d: &Document, id: &folio_core::ThreadId) -> String {
    let t = d.thread(id);
    let quote = t.map(|t| t.anchor.quote.trim()).filter(|q| !q.is_empty());
    let said = || t.and_then(|t| t.messages.first()).map(|m| agent::brief(&m.text));
    quote
        .map(|q| format!("«{}»", agent::brief(q)))
        .or_else(said)
        .unwrap_or_else(|| id.to_string())
}

/// The words of what holds Done, one for each blocker, for a host's own list.
pub fn holds(d: &Document, r: &Readiness, look: Look) -> Vec<String> {
    let empty = r.empty.then(|| look.tr("holds_empty"));
    let words = |t: Target| match &t {
        Target::Thread(id) => {
            let quote = d.thread(id).map(|t| t.anchor.quote.as_str()).filter(|q| !q.is_empty());
            let what = quote.map_or_else(|| id.to_string(), |q| format!("«{q}»"));
            look.tf("holds_thread", &[("what", &what)])
        }
        Target::Block(id) => look.tf("holds_rewriting", &[("what", &agent::name(d, id, false))]),
        Target::Decision(id) => look.tf("holds_waiting", &[("what", &agent::name(d, id, false))]),
        other => place_key(d, other),
    };
    empty.into_iter().chain(blockers(d, r).into_iter().map(words)).collect()
}

impl Window {
    /// The places that hold Done; none in a finished document.
    pub(crate) fn blockers(&self) -> Vec<Target> {
        if self.snap.document.done() {
            return Vec::new();
        }
        blockers(&self.snap.document, &self.snap.readiness)
    }

    /// Goes to the first thing that holds Done, or says why there is no place to go to.
    pub(crate) fn go_first(&mut self, tx: &mut Tx) {
        match self.blockers().into_iter().next() {
            Some(target) => self.go(target, tx),
            None if self.snap.readiness.empty => self.say(Notice::Empty, tx),
            None => {}
        }
    }

    /// The person's button: opens the list of what holds Done, or closes it.
    pub(crate) fn toggle_remaining(&mut self, tx: &mut Tx) {
        if self.close_remaining(tx) {
            return;
        }
        let all = self.blockers();
        let here = self.came_to().filter(|t| all.contains(t)).or(all.first());
        let Some(row) = here.map(|t| row_key(&self.snap.document, t)) else {
            return;
        };
        self.nav.remaining = Some(Back::of(tx));
        if self.nav.can.attention {
            tx.focus_when_shown(row, true);
        }
    }

    /// Closes the list. The focus goes back only when it was in the list: the person may have gone
    /// on to a place of the page with the list open.
    pub(crate) fn close_remaining(&mut self, tx: &mut Tx) -> bool {
        let Some(back) = self.nav.remaining.take() else {
            return false;
        };
        if tx.focus_within("remaining-list") {
            back.restore(tx);
        }
        true
    }

    /// After a snapshot: with nothing left to do there is no list.
    pub(crate) fn follow_remaining(&mut self) {
        if self.blockers().is_empty() {
            self.nav.remaining = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;
    use folio_core::Policy;

    #[test]
    fn what_holds_done_stands_in_the_order_of_the_page() {
        let mut d = sample::document();
        d.blocks[0].rewrite = true;
        d.blocks[1].rewrite = true;
        d.blocks.rotate_right(1);
        let got: Vec<String> = blockers(&d, &d.readiness(&Policy::cm()))
            .iter()
            .map(|t| place_key(&d, t))
            .collect();
        let threads = d.open_threads().map(|t| format!("thread-{}", t.id));
        let mut want: Vec<String> = threads.collect();
        assert!(!want.is_empty());
        want.extend(["block-goal", "block-r1", "decision-r1"].map(String::from));
        assert_eq!(got, want);
    }
}
