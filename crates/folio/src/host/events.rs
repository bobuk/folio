//! The event log `events` in the document's state (SPEC §5): JSON lines, append-only, each
//! with an id that grows by one; the cursor is the last id seen. Cooperating writers log what the
//! person (or CM's daemon) did; the agent's own ops are not logged, so a `wait` after an
//! answer does not wake on it. Questions typed in a plain editor get their event when a
//! reader finds them pending; so do instructions, and a kind changed there.

use std::fs;
use std::path::Path;

use folio_core::markdown::locate;
use folio_core::{
    ActionKind, Author, ContentVersion, Decision, Document, InstructionState, Message, MessageId, MessageKind,
    OptionId, Outcome, PartKind, Resolution, Selected, SuggestionId, SuggestionStatus, Thread, ThreadId,
};
use serde::{Deserialize, Serialize};

use super::home::DocFile;
use super::store::steady;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// The person asked: a new thread.
    Question,
    /// The person added to a thread.
    Reply,
    /// The person wrote an instruction, in a new thread or an old one.
    Instruction,
    /// The person gave a message another kind: a question is an instruction now (a new
    /// activation), or a message with no kind has one.
    KindChanged,
    /// The person took an instruction back: its message is a question now.
    Withdrawn,
    /// The person chose an option, confirmed the proposed one or wrote an own answer.
    Pick,
    Accepted,
    Rejected,
    Closed,
    /// A block changed by the person or by hand.
    Edited,
    /// The person put back an earlier version of a block.
    Restore,
    /// The person took an action of theirs back.
    Undo,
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
    /// The part of a decision the quote is in, by its name in the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<PartKind>,
    /// The option of that part, by its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<OptionId>,
    /// The text of that part, also of an option nobody chose; `block_text` is the answer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_text: Option<String>,
    /// All the words the person selected for the message, with the blocks or the message they are
    /// in, when they are more than the quote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<Selected>,
    /// The message's text, or the chosen option's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The kind of the message after the event; none in a log older than the kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<MessageKind>,
    /// The activation of the instruction the event is about: the precondition of a report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activation: Option<u32>,
    /// The state of that activation; a reader gives the one it has now ([`Event::refresh`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<InstructionState>,
    /// The block's text, so an answer needs no other call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_text: Option<String>,
    /// The block's content version: the base of a `suggest` or `revise`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<ContentVersion>,
    /// A pick: the blocks it asks to rewrite.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rewrite: Vec<String>,
    /// A restore or an undo: what it is, or the action it takes back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<ActionKind>,
    /// An undo: the event of the action it takes back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<u64>,
    /// A restore, or the undo of one: the version in the block's history it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<u64>,
    /// The later event that made this one void: nothing is to do about it. Never in the log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded: Option<u64>,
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
            part: None,
            option: None,
            part_text: None,
            selected: None,
            text: None,
            kind: None,
            activation: None,
            state: None,
            block_text: None,
            version: None,
            rewrite: Vec::new(),
            action: None,
            undoes: None,
            entry: None,
            superseded: None,
            again: false,
            result: None,
        }
    }

    pub(super) fn on_block(mut self, doc: &Document, block: &str) -> Event {
        if let Some(b) = doc.block(block) {
            self.block_text = Some(b.text());
            self.version = Some(b.content_version());
        }
        self.block = Some(block.to_string());
        self
    }

    /// It says what the answer of its block is, if that is a decision: a pick, a restore, or the
    /// undo of either.
    pub fn decides(&self) -> bool {
        match self.event {
            EventKind::Pick | EventKind::Restore => true,
            EventKind::Undo => !matches!(self.action, Some(ActionKind::Close | ActionKind::Accept)),
            _ => false,
        }
    }

    /// The event of `log` that made this one void: a later choice of its decision, or its undo.
    pub fn overtaken(&self, log: &[Event]) -> Option<u64> {
        let later = log.iter().rev().take_while(|e| e.id > self.id);
        let void = |e: &&Event| {
            e.event == EventKind::Undo && e.undoes == Some(self.id)
                || self.decides() && e.decides() && e.block == self.block
        };
        later.into_iter().find(void).map(|e| e.id)
    }

    /// The state its activation has in `doc`: a report or a withdrawal may have come between
    /// the event and its delivery.
    pub fn refresh(&mut self, doc: &Document) {
        let (Some(id), Some(n)) = (&self.message, self.activation) else {
            return;
        };
        let m = doc.thread(&id.thread).and_then(|t| t.message(id));
        if let Some(a) = m.and_then(|m| m.activations.get((n as usize).wrapping_sub(1))) {
            self.state = Some(a.state());
        }
    }
}

/// The log where it is in use now.
pub fn of(doc: &DocFile) -> Vec<Event> {
    steady(doc, |p| read(&p.events()))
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

/// An event of kind `kind` for message `id`.
pub fn message(doc: &Document, id: &MessageId, kind: EventKind, at: i64) -> Option<Event> {
    let t = doc.thread(&id.thread)?;
    let m = t.message(id)?;
    let mut e = Event::new(kind, at).on_block(doc, t.block());
    e.thread = Some(t.id.clone());
    e.message = Some(m.id.clone());
    e.quote = (!t.anchor.quote.is_empty()).then(|| t.anchor.quote.clone());
    if let Some(p) = &t.anchor.part {
        e.part = Some(p.kind);
        e.option = p.option.clone();
        e.part_text = doc.block(t.block()).and_then(|b| b.anchored_text(&t.anchor));
    }
    e.selected = m.selected.clone();
    e.text = Some(m.text.clone());
    e.kind = m.kind;
    e.activation = m.activation();
    e.state = m.instruction_state();
    Some(e)
}

/// What the change of a message's kind is, when its instruction moved on.
fn kind_change(old: &Message, new: &Message) -> Option<EventKind> {
    if new.kind == old.kind && new.activation() == old.activation() {
        return None;
    }
    let taken_back = old.kind == Some(MessageKind::Instruction) && new.kind != old.kind;
    Some(if taken_back {
        EventKind::Withdrawn
    } else {
        EventKind::KindChanged
    })
}

/// The last event in the log about an activation of `id`.
fn last_about<'a>(log: &'a [Event], id: &MessageId) -> Option<&'a Event> {
    log.iter()
        .rev()
        .find(|e| e.message.as_ref() == Some(id) && e.activation.is_some())
}

/// The event opened activation `n`.
fn gave(e: &Event, n: u32) -> bool {
    e.activation == Some(n) && e.event != EventKind::Withdrawn
}

/// The events the log lacks for instructions written, given or taken back in a plain editor.
pub fn missed(doc: &Document, log: &[Event], at: i64) -> Vec<Event> {
    let all = doc.threads.iter().flat_map(|t| &t.messages);
    all.filter_map(|m| {
        let (n, state) = (m.activation()?, m.instruction_state()?);
        let last = last_about(log, &m.id);
        let told = last.is_some_and(|e| gave(e, n));
        let kind = match state {
            InstructionState::Open if !told && log.iter().any(|e| e.message.as_ref() == Some(&m.id)) => {
                EventKind::KindChanged
            }
            InstructionState::Open if !told => EventKind::Instruction,
            InstructionState::Withdrawn if last.is_some_and(|e| e.event != EventKind::Withdrawn) => {
                EventKind::Withdrawn
            }
            _ => return None,
        };
        message(doc, &m.id, kind, at)
    })
    .collect()
}

/// The event that gave each open instruction of `doc`, by id.
pub fn open_instructions(doc: &Document, log: &[Event]) -> Vec<Event> {
    if doc.done() {
        return Vec::new();
    }
    let mut out: Vec<Event> = doc
        .open_instructions()
        .filter_map(|(_, m)| last_about(log, &m.id).filter(|e| m.activation().is_some_and(|n| gave(e, n))))
        .cloned()
        .collect();
    out.sort_by_key(|e| e.id);
    out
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
            let kind = match old.and_then(|o| o.message(&m.id)) {
                Some(was) => match kind_change(was, m) {
                    Some(kind) => kind,
                    None => continue,
                },
                None if m.kind == Some(MessageKind::Instruction) => EventKind::Instruction,
                None if old.is_none() => EventKind::Question,
                None => EventKind::Reply,
            };
            out.extend(message(after, &m.id, kind, at));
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
        if old.is_some_and(|o| o.content.same(&b.content)) {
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
    // A block taken out has no words any more: its event has only the id.
    for b in before.blocks.iter().filter(|b| after.block(&b.id).is_none()) {
        out.push(Event::new(EventKind::Edited, at).on_block(after, &b.id));
    }
    if after.done() && !before.done() {
        let mut e = Event::new(EventKind::Done, at);
        e.result = Some(Box::new(after.outcome()));
        out.push(e);
    }
    out
}

/// What waits for the agent (SPEC §5) in an open document: a question no message answers, in
/// an open thread, or an open instruction, in any thread.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pending {
    pub message: MessageId,
    pub thread: ThreadId,
    /// None for a message older than the kinds: it is asked as a question.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<MessageKind>,
    /// Of an instruction, or of a question that was one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<InstructionState>,
    /// The current activation: the precondition of a report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activation: Option<u32>,
    /// The thread is closed: it takes a report, but no answer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    pub block: String,
    pub quote: String,
    /// The part of a decision the quote is in, and the option it is of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<PartKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<OptionId>,
    /// The text of that part now; left out when the part is gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_text: Option<String>,
    /// Where the quote is now, in its part.
    pub anchor: Resolution,
    /// All the words the person selected for it, when they are more than the quote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<Selected>,
    pub text: String,
    pub block_text: String,
    pub version: Option<ContentVersion>,
}

fn waits(doc: &Document, t: &Thread, m: &Message) -> Pending {
    let b = doc.block(t.block());
    let text = b.map(|b| b.text()).unwrap_or_default();
    Pending {
        message: m.id.clone(),
        thread: t.id.clone(),
        kind: m.kind,
        state: m.instruction_state(),
        activation: m.activation(),
        closed: t.closed(),
        block: t.block().to_string(),
        quote: t.anchor.quote.clone(),
        part: t.anchor.part.as_ref().map(|p| p.kind),
        option: t.anchor.part.as_ref().and_then(|p| p.option.clone()),
        part_text: b
            .filter(|_| t.anchor.part.is_some())
            .and_then(|b| b.anchored_text(&t.anchor)),
        anchor: match b {
            _ if t.anchor.is_whole_block() => Resolution::WholeBlock,
            _ => doc.find(&t.anchor).resolution(),
        },
        selected: m.selected.clone(),
        text: m.text.clone(),
        version: b.map(|b| b.content_version()),
        block_text: text,
    }
}

pub fn pending(doc: &Document) -> Vec<Pending> {
    if doc.done() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for t in &doc.threads {
        let asked: Vec<&MessageId> = t.unanswered().map(|m| &m.id).collect();
        let all = t
            .messages
            .iter()
            .filter(|m| m.open_instruction() || asked.contains(&&m.id));
        out.extend(all.map(|m| waits(doc, t, m)));
    }
    out
}

/// A thread's part in a line for a person or a log: ` option_text o0001`; empty with none.
pub fn part_name(part: Option<PartKind>, option: Option<&OptionId>) -> String {
    let option = option.map(|o| format!(" {o}")).unwrap_or_default();
    part.map(|p| format!(" {p}{option}")).unwrap_or_default()
}

/// The words selected for a message in such a line: ` selected in goal, p1 «…»`; none, nothing.
pub fn selected_words(s: Option<&Selected>) -> String {
    let Some(s) = s else { return String::new() };
    let place = match &s.of {
        Some(m) => format!(" of {m}"),
        None if s.blocks.is_empty() => String::new(),
        None => format!(" in {}", s.blocks.join(", ")),
    };
    format!(" selected{place} «{}»", s.text)
}

/// Where words are in a block, for `folio ask --quote`.
pub fn find_quote(doc: &Document, block: &str, quote: &str) -> Option<Resolution> {
    doc.block(block).map(|b| locate(&b.text(), quote))
}
