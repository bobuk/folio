//! An action of the person with all that is needed to take it back: what it changed, as it was and
//! as it left it, and what depended on it (SPEC §4).

use serde::{Deserialize, Serialize};

use super::Kind;
use crate::model::{
    ActionKind, Anchor, Author, Block, Content, ContentVersion, Decision, Document, Message, MessageId, Passage,
    Suggestion, SuggestionId, SuggestionStatus, Thread, ThreadId,
};

/// The answer of a decision and who stands behind it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Answer {
    pub chosen: Option<usize>,
    pub own: Option<String>,
    pub decided_by: Author,
    pub confirmed_at: Option<ContentVersion>,
}

impl Answer {
    pub fn of(d: &Decision) -> Answer {
        Answer {
            // The own answer is the answer: a file does not keep the option it replaced.
            chosen: d.chosen.filter(|_| d.own.is_none()),
            own: d.own.clone(),
            decided_by: d.decided_by,
            confirmed_at: d.confirmed_at.filter(|_| d.decided_by == Author::Person),
        }
    }

    pub fn says(&self, other: &Answer) -> bool {
        (self.chosen, &self.own) == (other.chosen, &other.own)
    }
}

/// The heading and the words of a block, with who wrote them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Words {
    pub heading: Option<String>,
    pub content: Content,
    pub author: Author,
    pub rewrite: bool,
}

impl Words {
    pub fn of(b: &Block) -> Words {
        Words {
            heading: b.heading.clone(),
            content: b.content.clone(),
            author: b.author,
            rewrite: b.rewrite,
        }
    }

    pub fn same(&self, other: &Words) -> bool {
        self.heading == other.heading && self.content.same(&other.content)
    }
}

/// What an action changed: as it was, and as the action left it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Change {
    /// The answer to the question with this wording.
    Answer {
        wording: ContentVersion,
        was: Answer,
        left: Answer,
        author: Author,
        /// The block itself had to be rewritten.
        rewrite: bool,
    },
    Words {
        was: Words,
        left: Words,
    },
    /// The words, by a suggestion of the thread at this anchor.
    Suggestion {
        was: Words,
        left: Words,
        anchor: Anchor,
    },
    /// The thread closed.
    Thread,
}

/// A block that depended on the changed one, as it was when the action was done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Dependent {
    block: String,
    version: ContentVersion,
    /// It had to be rewritten for the changed block already.
    owed: bool,
    /// The other blocks it depends on.
    others: Vec<(String, ContentVersion)>,
}

/// What was in a thread.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Said {
    thread: ThreadId,
    messages: usize,
    /// Instructions with how many of their activations had a report.
    reports: Vec<(MessageId, usize)>,
}

impl Said {
    fn of(t: &Thread) -> Said {
        let reports = t.messages.iter().map(|m| (m.id.clone(), reports(m)));
        Said {
            thread: t.id.clone(),
            messages: t.messages.len(),
            reports: reports.filter(|(_, n)| *n > 0).collect(),
        }
    }
}

fn reports(m: &Message) -> usize {
    m.activations.iter().filter(|a| a.report.is_some()).count()
}

/// A done action of the person, with all that is needed to take it back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub kind: ActionKind,
    /// The host's number of the action: the file host's event about it.
    pub id: u64,
    /// When it was done, in seconds since the epoch.
    pub at: i64,
    pub block: String,
    pub thread: Option<ThreadId>,
    pub suggestion: Option<SuggestionId>,
    /// The version a restore put back.
    pub version: Option<u64>,
    /// The host's last saved version when it was done: later ones came after it.
    pub saved: u64,
    /// The blocks whose change had already asked to rewrite this one, as the host knows it.
    pub wanted: Vec<String>,
    /// The blocks a restore asked to rewrite it for.
    pub gave: Vec<String>,
    /// What the threads of the block (or the closed one) had: the rest came after.
    said: Vec<Said>,
    /// Suggestions that waited for the person until it changed their block.
    pub(super) expired: Vec<SuggestionId>,
    pub(super) change: Change,
    dependents: Vec<Dependent>,
}

impl Action {
    /// What the person's op `kind` did between `before` and `after`; `None` for an op that is not
    /// undone, or that changed nothing.
    pub fn of(before: &Document, after: &Document, kind: &Kind) -> Option<Action> {
        let mut thread = None;
        let mut suggestion = None;
        let mut version = None;
        let mut gave = Vec::new();
        let (action, block) = match kind {
            Kind::Pick { block, .. } => (ActionKind::Pick, block.clone()),
            Kind::Own { block, .. } => (ActionKind::Own, block.clone()),
            Kind::Edit { block, .. } if before.block(block)?.content.decision().is_some() => {
                (ActionKind::Own, block.clone())
            }
            Kind::Edit { block, .. } => (ActionKind::Edit, block.clone()),
            Kind::Restore {
                block,
                version: v,
                stale,
                ..
            } => {
                version = Some(*v);
                gave.clone_from(stale);
                (ActionKind::Restore, block.clone())
            }
            Kind::CloseThread { thread: id } => {
                thread = Some(id.clone());
                (ActionKind::Close, after.thread(id)?.block().to_string())
            }
            Kind::Accept { suggestion: id, .. } => {
                let t = after.suggestion(id)?.0;
                thread = Some(t.id.clone());
                suggestion = Some(id.clone());
                (ActionKind::Accept, t.block().to_string())
            }
            _ => return None,
        };
        let change = match action {
            ActionKind::Close => {
                let id = thread.as_ref()?;
                (!before.thread(id)?.closed() && after.thread(id)?.closed()).then_some(Change::Thread)?
            }
            ActionKind::Pick | ActionKind::Own => {
                let (old, new) = (before.block(&block)?, after.block(&block)?);
                let (a, b) = (old.content.decision()?, new.content.decision()?);
                let (was, left) = (Answer::of(a), Answer::of(b));
                (was != left).then_some(Change::Answer {
                    wording: b.question_version(),
                    was,
                    left,
                    author: old.author,
                    rewrite: old.rewrite,
                })?
            }
            _ => {
                let (was, left) = (Words::of(before.block(&block)?), Words::of(after.block(&block)?));
                match &thread {
                    Some(t) => Change::Suggestion {
                        was,
                        left,
                        anchor: before.thread(t)?.anchor.clone(),
                    },
                    None if was.same(&left) => return None,
                    None => Change::Words { was, left },
                }
            }
        };
        let dependents = match &change {
            Change::Thread => Vec::new(),
            Change::Answer { was, left, .. } if was.says(left) => Vec::new(),
            _ => dependents(before, &block),
        };
        let mine = |t: &&Thread| t.block() == block || Some(&t.id) == thread.as_ref();
        let said = after.threads.iter().filter(mine).map(Said::of).collect();
        let waited = |s: &&Suggestion| s.status == SuggestionStatus::Proposed;
        let now = |id: &SuggestionId| after.suggestion(id).map(|(_, s)| s.status);
        let expired = before.threads.iter().flat_map(|t| &t.suggestions).filter(waited);
        let expired = expired.filter(|s| now(&s.id) == Some(SuggestionStatus::Stale));
        let expired = expired.map(|s| s.id.clone()).collect();
        Some(Action {
            kind: action,
            id: 0,
            at: 0,
            thread,
            suggestion,
            version,
            saved: 0,
            wanted: Vec::new(),
            gave,
            said,
            expired,
            change,
            dependents,
            block,
        })
    }

    /// The blocks that had to be rewritten for the changed one before the action, as the host
    /// keeps it. Without its word that is every one that was marked.
    pub fn owed(&mut self, blocks: &[String]) {
        for d in &mut self.dependents {
            d.owed = blocks.contains(&d.block);
        }
    }

    /// The blocks that depend on the changed one and that this action alone gave something to do:
    /// they were not touched since, and owed nothing before.
    pub fn free(&self, doc: &Document) -> Vec<String> {
        let same = |id: &str, v: ContentVersion| doc.block(id).is_some_and(|b| b.content_version() == v);
        let mine = self.dependents.iter().filter(|d| !d.owed && same(&d.block, d.version));
        mine.map(|d| d.block.clone()).collect()
    }

    /// The blocks that need no rewrite once it is undone, for a host that does not keep what each
    /// mark is for: nothing else they depend on changed either.
    pub fn settles(&self, doc: &Document) -> Vec<String> {
        let mut out = self.free(doc);
        let still = |(id, v): &(String, ContentVersion)| doc.block(id).is_some_and(|b| b.content_version() == *v);
        out.retain(|id| {
            let d = self.dependents.iter().find(|d| d.block == *id);
            d.is_some_and(|d| d.others.iter().all(still))
        });
        out
    }

    /// The blocks that depended on the changed one and say something else since, or are gone.
    pub fn followed(&self, doc: &Document) -> Vec<String> {
        let other = |d: &&Dependent| doc.block(&d.block).is_none_or(|b| b.content_version() != d.version);
        let all = self.dependents.iter().filter(other);
        all.map(|d| d.block.clone()).collect()
    }

    /// The messages the agent wrote after it, in its thread or on its block, and the instructions
    /// there it reported on.
    pub fn replies(&self, doc: &Document) -> Vec<MessageId> {
        let mut out = Vec::new();
        for t in &doc.threads {
            if t.block() != self.block && Some(&t.id) != self.thread.as_ref() {
                continue;
            }
            let then = self.said.iter().find(|s| s.thread == t.id);
            let old = then.map_or(0, |s| s.messages);
            for (i, m) in t.messages.iter().enumerate() {
                let reported = then.and_then(|s| s.reports.iter().find(|(id, _)| *id == m.id));
                let new = m.author == Author::Agent && i >= old;
                if new || reports(m) > reported.map_or(0, |(_, n)| *n) {
                    out.push(m.id.clone());
                }
            }
        }
        out
    }

    /// What the action left at its block, as a reader saw it, for a comparison with what is there
    /// now; none for a thread.
    pub fn left(&self, doc: &Document) -> Option<Passage> {
        match &self.change {
            Change::Thread => None,
            Change::Words { left, .. } | Change::Suggestion { left, .. } => {
                let b = doc.block(&self.block);
                Some(Passage {
                    section: b.and_then(|b| b.section),
                    heading: left.heading.clone().filter(|h| !h.trim().is_empty()),
                    body: Passage::body_of(&left.content),
                })
            }
            Change::Answer { left, .. } => {
                let mut b = doc.block(&self.block)?.clone();
                if let Content::Decision(d) = &mut b.content {
                    d.chosen = left.chosen.filter(|i| *i < d.options.len());
                    d.own.clone_from(&left.own);
                }
                Some(Passage::of(&b))
            }
        }
    }
}

fn dependents(doc: &Document, block: &str) -> Vec<Dependent> {
    let version = |id: &String| Some((id.clone(), doc.block(id)?.content_version()));
    let on = doc.blocks.iter().filter(|b| b.depends_on.iter().any(|d| d == block));
    on.map(|b| Dependent {
        block: b.id.clone(),
        version: b.content_version(),
        owed: b.rewrite,
        others: b
            .depends_on
            .iter()
            .filter(|d| *d != block)
            .filter_map(version)
            .collect(),
    })
    .collect()
}
