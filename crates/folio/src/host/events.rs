//! The event log `.folio/<name>.events` (SPEC §5): JSON lines, append-only, each with an
//! id that grows by one; the cursor is the last id seen. Cooperating writers log what the
//! person (or CM's daemon) did; the agent's own ops are not logged, so a `wait` after an
//! answer does not wake on it. Questions typed in a plain editor get their event when a
//! reader finds them pending.

use std::fs;
use std::path::Path;

use folio_core::markdown::locate;
use folio_core::{
    Author, ContentVersion, Decision, Document, MessageId, Outcome, Resolution, SuggestionId, SuggestionStatus,
    ThreadId,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// The person asked: a new thread.
    Question,
    /// The person added to a thread.
    Reply,
    /// The person chose an option, confirmed the proposed one or wrote an own answer.
    Pick,
    Accepted,
    Rejected,
    Closed,
    /// A block changed by the person or by hand.
    Edited,
    Done,
}

/// One event. Fields that do not apply are left out of the JSON.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: u64,
    pub event: EventKind,
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<ThreadId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<MessageId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<SuggestionId>,
    /// The anchored words of the thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    /// The message's text, or the chosen option's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The block's text, so an answer needs no other call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_text: Option<String>,
    /// The block's content version: the base of a `suggest` or `revise`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<ContentVersion>,
    /// A pick: the blocks it asks to rewrite.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rewrite: Vec<String>,
    /// An earlier event said again: the agent has not finished with it. Never in the log.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
    /// At Done: the result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Box<Outcome>>,
}

impl Event {
    pub fn new(event: EventKind, at: i64) -> Event {
        Event {
            id: 0,
            event,
            at,
            block: None,
            thread: None,
            message: None,
            suggestion: None,
            quote: None,
            text: None,
            block_text: None,
            version: None,
            rewrite: Vec::new(),
            again: false,
            result: None,
        }
    }

    fn on_block(mut self, doc: &Document, block: &str) -> Event {
        if let Some(b) = doc.block(block) {
            self.block_text = Some(b.text());
            self.version = Some(b.content_version());
        }
        self.block = Some(block.to_string());
        self
    }
}

/// The log as it is; lines that do not read are skipped.
pub fn read(path: &Path) -> Vec<Event> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Gives the events ids after the log's last one and appends them.
pub fn append(path: &Path, mut events: Vec<Event>) -> std::io::Result<Vec<Event>> {
    let first = read(path).last().map_or(1, |e| e.id + 1);
    for (id, e) in (first..).zip(events.iter_mut()) {
        e.id = id;
    }
    let lines: Vec<String> = events.iter().filter_map(|e| serde_json::to_string(e).ok()).collect();
    super::store::append(path, &lines)?;
    Ok(events)
}

/// A question or reply event for message `id`.
pub fn question(doc: &Document, id: &MessageId, kind: EventKind, at: i64) -> Option<Event> {
    let t = doc.thread(&id.thread)?;
    let m = t.message(id)?;
    let mut e = Event::new(kind, at).on_block(doc, t.block());
    e.thread = Some(t.id.clone());
    e.message = Some(m.id.clone());
    e.quote = (!t.anchor.quote.is_empty()).then(|| t.anchor.quote.clone());
    e.text = Some(m.text.clone());
    Some(e)
}

/// The choice and who stands behind it: confirming the agent's option changes only the second.
fn choice(d: &Decision) -> impl PartialEq + '_ {
    (d.chosen, &d.own, d.decided_by, d.confirmed_at)
}

/// What the person did between `before` and `after` (one op of theirs).
pub fn of_change(before: &Document, after: &Document, by: Author, at: i64) -> Vec<Event> {
    if by == Author::Agent {
        return Vec::new();
    }
    let mut out = Vec::new();
    for t in &after.threads {
        let old = before.thread(&t.id);
        for m in t.messages.iter().filter(|m| m.author == Author::Person) {
            if old.is_some_and(|o| o.message(&m.id).is_some()) {
                continue;
            }
            let kind = if old.is_none() {
                EventKind::Question
            } else {
                EventKind::Reply
            };
            out.extend(question(after, &m.id, kind, at));
        }
        if t.closed() && old.is_some_and(|o| !o.closed()) {
            let mut e = Event::new(EventKind::Closed, at).on_block(after, t.block());
            e.thread = Some(t.id.clone());
            out.push(e);
        }
        for s in &t.suggestions {
            let was = old
                .and_then(|o| o.suggestions.iter().find(|x| x.id == s.id))
                .map(|x| x.status);
            let kind = match s.status {
                SuggestionStatus::Accepted => EventKind::Accepted,
                SuggestionStatus::Rejected => EventKind::Rejected,
                _ => continue,
            };
            if was != Some(s.status) {
                let mut e = Event::new(kind, at).on_block(after, t.block());
                e.thread = Some(t.id.clone());
                e.suggestion = Some(s.id.clone());
                e.text = Some(s.text.clone());
                out.push(e);
            }
        }
    }
    for b in &after.blocks {
        let old = before.block(&b.id);
        if old.map(|o| &o.content) == Some(&b.content) {
            continue;
        }
        let kind = match (old.and_then(|o| o.content.decision()), b.content.decision()) {
            (Some(x), Some(y)) if choice(x) != choice(y) => EventKind::Pick,
            _ => EventKind::Edited,
        };
        let mut e = Event::new(kind, at).on_block(after, &b.id);
        if kind == EventKind::Pick {
            e.text = Some(b.text());
        }
        out.push(e);
    }
    if after.done() && !before.done() {
        let mut e = Event::new(EventKind::Done, at);
        e.result = Some(Box::new(after.outcome()));
        out.push(e);
    }
    out
}

/// A pending question (SPEC §5): a question no message answers, in an open thread of an
/// open document.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pending {
    pub message: MessageId,
    pub thread: ThreadId,
    pub block: String,
    pub quote: String,
    /// Where the quote is now.
    pub anchor: Resolution,
    pub text: String,
    pub block_text: String,
    pub version: Option<ContentVersion>,
}

pub fn pending(doc: &Document) -> Vec<Pending> {
    if doc.done() {
        return Vec::new();
    }
    doc.threads
        .iter()
        .flat_map(|t| t.unanswered().map(move |m| (t, m)))
        .map(|(t, m)| {
            let b = doc.block(t.block());
            let text = b.map(|b| b.text()).unwrap_or_default();
            Pending {
                message: m.id.clone(),
                thread: t.id.clone(),
                block: t.block().to_string(),
                quote: t.anchor.quote.clone(),
                anchor: if t.anchor.is_whole_block() {
                    Resolution::WholeBlock
                } else {
                    folio_core::markdown::resolve(&t.anchor, &text)
                },
                text: m.text.clone(),
                version: b.map(|b| b.content_version()),
                block_text: text,
            }
        })
        .collect()
}

/// Where words are in a block, for `folio ask --quote`.
pub fn find_quote(doc: &Document, block: &str, quote: &str) -> Option<Resolution> {
    doc.block(block).map(|b| locate(&b.text(), quote))
}
