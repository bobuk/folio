//! What happened between two snapshots of a document that the person may want to hear of: only
//! what the agent did, and only what is still so. Nothing here knows the window or the time.

use std::collections::BTreeSet;

use folio_core::{Author, Block, Document, MessageId, MessageKind, SuggestionId, SuggestionStatus, Thread, ThreadId};

use super::{NotificationMode, NotificationTarget, Waits};
use crate::host::Snapshot;
use crate::texts::{self, Lang};

/// One thing the agent did.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Event {
    /// A decision waits for the person, or asks something else now.
    Waiting(String),
    /// A message in answer to a question of the person.
    Reply(MessageId),
    /// A suggestion in answer to one.
    Suggested(SuggestionId),
    /// A block that had to be rewritten is.
    Edited(String),
    /// The agent finished with the choice made at `at`.
    Completed { block: String, at: i64 },
}

/// A choice the agent finished with: its block, when it was made, and when the agent finished.
pub(crate) type Finished = (String, i64, i64);

/// The choices the agent has finished with.
pub(crate) fn finished(s: &Snapshot) -> impl Iterator<Item = Finished> + '_ {
    let picks = s.agent.picks.iter();
    picks.filter_map(|(b, p)| Some((b.clone(), p.at, p.completed?)))
}

/// The block may be the agent's. Whether its last change is, the window asks the host: a block
/// changed by hand, put back or undone has the same author.
fn by_agent(b: &Block) -> bool {
    b.author == Author::Agent
}

/// The question `m` answers: the message it names, else the last one of the person before it.
fn answers_question(t: &Thread, named: Option<&MessageId>, before: usize) -> bool {
    let named = named.and_then(|id| t.message(id));
    let asked = named.or_else(|| t.messages[..before].iter().rev().find(|m| m.author == Author::Person));
    asked.is_some_and(|m| m.author == Author::Person && m.kind != Some(MessageKind::Instruction))
}

/// What the agent did from `old` to `new`, both read well; of an event about a block
/// ([`Event::block`]) it is still to be asked whose it is. `known`: the choices that were finished
/// before, in any snapshot: a reload, an undo or a lost status says none of them again.
pub(crate) fn between(old: &Snapshot, new: &Snapshot, known: &BTreeSet<Finished>) -> Vec<Event> {
    let (was, now) = (&old.document, &new.document);
    let mut out = Vec::new();
    for id in &new.readiness.waiting {
        let Some(b) = now.block(id).filter(|b| by_agent(b)) else {
            continue;
        };
        let question = |b: &Block| b.content.decision().map(|d| d.question_version());
        let same = was.block(id).and_then(question) == question(b);
        if !old.readiness.waiting.contains(id) || !same {
            out.push(Event::Waiting(id.clone()));
        }
    }
    for t in now.threads.iter().filter(|t| !t.closed()) {
        let had = was.thread(&t.id);
        for (i, m) in t.messages.iter().enumerate() {
            let new = m.author == Author::Agent && had.is_none_or(|h| h.message(&m.id).is_none());
            if new && answers_question(t, m.in_reply_to.as_ref(), i) {
                out.push(Event::Reply(m.id.clone()));
            }
        }
        for s in t.suggestions.iter().filter(|s| s.status == SuggestionStatus::Proposed) {
            let new = had.is_none_or(|h| h.suggestions.iter().all(|x| x.id != s.id));
            if new && answers_question(t, s.in_reply_to.as_ref(), t.messages.len()) {
                out.push(Event::Suggested(s.id.clone()));
            }
        }
    }
    for b in now.blocks.iter().filter(|b| !b.rewrite && by_agent(b)) {
        let had = was.block(&b.id).filter(|h| h.rewrite);
        if had.is_some_and(|h| h.content_version() != b.content_version()) {
            out.push(Event::Edited(b.id.clone()));
        }
    }
    // An older choice than the one before is back: the person took the later one back.
    let back = |b: &str, at: i64| old.agent.picks.get(b).is_some_and(|p| p.at > at);
    let done = finished(new).filter(|f| !known.contains(f) && !back(&f.0, f.1));
    out.extend(done.map(|(block, at, _)| Event::Completed { block, at }));
    out
}

/// The choices a revision of `block` belongs to: those that made it to be rewritten.
pub(crate) fn choices_of(old: &Snapshot, new: &Snapshot, block: &str) -> Vec<(String, i64)> {
    let depends = |on: &str| {
        let b = new.document.block(block);
        b.is_some_and(|b| b.depends_on.iter().any(|d| d == on))
    };
    let picks = old.agent.picks.iter().chain(&new.agent.picks);
    let mine = picks.filter(|(id, p)| depends(id) || p.needs.iter().any(|n| n == block));
    mine.map(|(id, p)| (id.clone(), p.at)).collect()
}

impl Event {
    /// The person wants to hear of it in this mode.
    pub fn told_in(&self, mode: NotificationMode) -> bool {
        match mode {
            NotificationMode::All => true,
            NotificationMode::Needed => !matches!(self, Event::Edited(_) | Event::Completed { .. }),
            NotificationMode::Nothing => false,
        }
    }

    /// It is still so in `s`; `looked`: the messages the person has seen in the window.
    pub fn stands(&self, s: &Snapshot, looked: &BTreeSet<MessageId>) -> bool {
        match self {
            Event::Completed { block, at } => {
                s.agent.picks.get(block).is_some_and(|p| p.at == *at) && s.document.block(block).is_some()
            }
            other => other.target().stands(s, looked),
        }
    }

    /// The block whose words changed: the person may have changed them too.
    pub fn block(&self) -> Option<&str> {
        match self {
            Event::Waiting(b) | Event::Edited(b) => Some(b),
            _ => None,
        }
    }

    pub fn target(&self) -> NotificationTarget {
        match self {
            Event::Waiting(b) => NotificationTarget::Decision(b.clone()),
            Event::Reply(m) => NotificationTarget::Message(m.clone()),
            Event::Suggested(s) => NotificationTarget::Suggestion(s.clone()),
            Event::Edited(block) | Event::Completed { block, .. } => NotificationTarget::Edit(block.clone()),
        }
    }
}

/// The thread ends with words of somebody else that the person has not looked at.
pub(crate) fn fresh(t: &Thread, looked: &BTreeSet<MessageId>) -> bool {
    let last = t.messages.last();
    !t.closed() && last.is_some_and(|m| m.author != Author::Person && !looked.contains(&m.id))
}

fn thread_of<'a>(d: &'a Document, t: &NotificationTarget) -> Option<&'a Thread> {
    match t {
        NotificationTarget::Message(id) => d.threads.iter().find(|t| t.message(id).is_some()),
        NotificationTarget::Suggestion(id) => d.suggestion(id).map(|(t, _)| t),
        _ => None,
    }
}

impl NotificationTarget {
    /// The place is in `s` and still is what it was told of.
    pub(crate) fn stands(&self, s: &Snapshot, looked: &BTreeSet<MessageId>) -> bool {
        let d = &s.document;
        match self {
            NotificationTarget::Decision(b) => s.readiness.waiting.contains(b),
            NotificationTarget::Message(id) => {
                !looked.contains(id) && thread_of(d, self).is_some_and(|t| fresh(t, looked))
            }
            NotificationTarget::Suggestion(id) => d
                .suggestion(id)
                .is_some_and(|(t, x)| !t.closed() && x.status == SuggestionStatus::Proposed),
            NotificationTarget::Edit(b) => d.block(b).is_some_and(|b| !b.rewrite),
        }
    }

    /// Where it comes among others: decisions, answers, edits; in the order of the page in each.
    fn rank(&self, d: &Document) -> (u8, usize, usize) {
        let at = |b: &str| d.blocks.iter().position(|x| x.id == b).unwrap_or(usize::MAX);
        match self {
            NotificationTarget::Decision(b) => (0, at(b), 0),
            NotificationTarget::Edit(b) => (2, at(b), 0),
            _ => {
                let t = thread_of(d, self);
                let n = t.and_then(|t| d.threads.iter().position(|x| x.id == t.id));
                (1, t.map_or(usize::MAX, |t| at(t.block())), n.unwrap_or(usize::MAX))
            }
        }
    }
}

/// The places in the order a click chooses from, each once.
pub(crate) fn in_order(d: &Document, all: impl IntoIterator<Item = NotificationTarget>) -> Vec<NotificationTarget> {
    let mut out: Vec<NotificationTarget> = Vec::new();
    for t in all {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out.sort_by_key(|t| t.rank(d));
    out
}

/// How many of each there are, in a few words: no quotation, no note, no path.
pub(crate) fn summary(d: &Document, targets: &[NotificationTarget], lang: Lang) -> String {
    let mut threads: BTreeSet<&ThreadId> = BTreeSet::new();
    let (mut waiting, mut edits) = (BTreeSet::new(), BTreeSet::new());
    for t in targets {
        match t {
            NotificationTarget::Decision(b) => {
                waiting.insert(b);
            }
            NotificationTarget::Edit(b) => {
                edits.insert(b);
            }
            _ => threads.extend(thread_of(d, t).map(|t| &t.id)),
        }
    }
    // A decision that was rewritten and waits is one thing to do.
    edits.retain(|b| !waiting.contains(b));
    let counts = [
        ("notify_waiting", waiting.len()),
        ("notify_replies", threads.len()),
        ("notify_edits", edits.len()),
    ];
    let parts = counts.into_iter().filter(|(_, n)| *n > 0);
    let parts = parts.map(|(key, n)| texts::tf(lang, key, &[("n", &n.to_string())]));
    parts.collect::<Vec<_>>().join(" · ")
}

/// What waits for the person in `s`.
pub(crate) fn waits(s: &Snapshot, looked: &BTreeSet<MessageId>) -> Waits {
    let threads = s.document.threads.iter().filter(|t| fresh(t, looked));
    Waits {
        decisions: s.readiness.waiting.iter().cloned().collect(),
        threads: threads.map(|t| t.id.clone()).collect(),
    }
}
