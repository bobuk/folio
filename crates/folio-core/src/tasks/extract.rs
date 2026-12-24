//! From a document to its tasks. What is a step is decided by structure, never by words:
//!
//! 1. A text block of the section `what` ([`Section::What`]) is a step block.
//! 2. So is a text block of no section whose id is `steps` or `step`, alone or followed by `-`,
//!    `_` or a digit (`steps-server`, `step2`), or that has the class `.steps` or `.step`.
//! 3. A decision is never a step, and neither is a block of another section.
//! 4. Each item of a list that stands in a step block is one task; nested lists, paragraphs and
//!    code under the item are its words. The words around the list are kept with each source.
//! 5. A step block with no list is one task.
//!
//! An edge comes only from `depends_on`: on a step block it makes each task of the one follow each
//! task of the other; on a decision it is context; on another block it is nothing here. Items of
//! one list, and blocks that stand side by side, do not depend on each other.

use std::collections::BTreeMap;

use super::steps::{self, Steps};
use super::{Plan, RelatedDecision, RelatedInstruction, Source, Task, TaskId};
use crate::model::{Block, ContentVersion, Document, InstructionState, MessageId, Resolution, Section, byte_range};
use crate::result::{Choice, InstructionOutcome, Outcome};

/// The block holds steps (the rules above).
pub fn is_step(b: &Block) -> bool {
    if b.content.decision().is_some() {
        return false;
    }
    let named = |id: &str| {
        let rest = id.strip_prefix("steps").or_else(|| id.strip_prefix("step"));
        rest.is_some_and(|r| r.is_empty() || r.starts_with(|c: char| c == '-' || c == '_' || c.is_ascii_digit()))
    };
    match b.section {
        Some(s) => s == Section::What,
        None => named(&b.id) || b.attrs.classes.iter().any(|c| c == "steps" || c == "step"),
    }
}

/// A step block with its tasks and where each one is in its words.
struct Found<'a> {
    block: &'a Block,
    steps: Steps,
    ids: Vec<TaskId>,
}

impl Found<'_> {
    /// The task an instruction is about, by the place of its thread. `None`: it is about several,
    /// or about none.
    fn of(&self, doc: &Document, i: &InstructionOutcome) -> Option<&TaskId> {
        if self.ids.len() < 2 {
            return self.ids.first();
        }
        let text = self.block.text();
        let anchor = &doc.thread(&i.thread)?.anchor;
        let inside = match self.block.resolve(anchor) {
            Resolution::WholeBlock => return None,
            Resolution::Resolved { start, end } => {
                let at = byte_range(&text, start..end);
                let within = |r: &std::ops::Range<usize>| r.start <= at.start && at.end <= r.end;
                self.steps.items.iter().position(|s| within(&s.range))
            }
            // The words moved or are there twice: only one item can have them.
            _ => {
                let mut with = self.steps.items.iter().enumerate();
                let first = with.find(|(_, s)| s.text.contains(&i.quote)).map(|(n, _)| n);
                first.filter(|_| !with.any(|(_, s)| s.text.contains(&i.quote)))
            }
        };
        self.ids.get(inside?)
    }
}

fn found(b: &Block) -> Found<'_> {
    let steps = steps::steps(&b.text());
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let mut id = |text: &str| {
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let n = seen.entry(words.clone()).or_default();
        *n += 1;
        TaskId::of(&("item", &b.id, words, *n))
    };
    let mut ids: Vec<TaskId> = steps.items.iter().map(|i| id(&i.text)).collect();
    let empty = b.text().trim().is_empty() && b.heading.is_none();
    if ids.is_empty() && !empty {
        ids.push(TaskId::of(&("block", &b.id)));
    }
    Found { block: b, steps, ids }
}

fn related(i: &InstructionOutcome) -> RelatedInstruction {
    RelatedInstruction {
        message: i.message.clone(),
        block: i.block.clone(),
        quote: i.quote.clone(),
        text: i.text.clone(),
        state: i.state,
        remaining: i.remaining,
        report: i.report.clone(),
    }
}

fn tasks_of(f: &Found, doc: &Document, all: &[Found]) -> Vec<Task> {
    let b = f.block;
    let (mut decisions, mut depends_on, mut missing) = (Vec::new(), Vec::new(), Vec::new());
    for d in b.depends_on.iter().filter(|d| **d != b.id) {
        match (all.iter().find(|o| o.block.id == *d), doc.block(d)) {
            (Some(o), _) => depends_on.extend(o.ids.iter().cloned()),
            (None, Some(o)) if o.content.decision().is_some() => decisions.push(d.clone()),
            (None, Some(_)) => {}
            (None, None) => missing.push(d.clone()),
        }
    }
    let text = b.text();
    let task = |n: usize, id: &TaskId| {
        let item = f.steps.items.get(n);
        let words = item.map_or(text.trim(), |i| i.text.as_str());
        let title = match (item, &b.heading) {
            (None, Some(h)) => steps::title(h),
            _ => steps::title(words),
        };
        Task {
            id: id.clone(),
            version: ContentVersion::of(&()),
            title,
            description: words.to_owned(),
            selected: item.is_none_or(|i| !i.ticked),
            sources: vec![Source {
                block: b.id.clone(),
                heading: b.heading.clone(),
                item: item.map(|_| n + 1),
                message: None,
                text: words.to_owned(),
                around: item.map(|_| f.steps.around.clone()).unwrap_or_default(),
            }],
            decisions: decisions.clone(),
            instructions: Vec::new(),
            depends_on: depends_on.clone(),
            missing: missing.clone(),
            merged: Vec::new(),
        }
    };
    f.ids.iter().enumerate().map(|(n, id)| task(n, id)).collect()
}

/// The id of the task made of an instruction.
pub(super) fn message_task(m: &MessageId) -> TaskId {
    TaskId::of(&("message", m))
}

/// A task of its own made of instruction `i`, where the person wants one.
pub(super) fn of_instruction(doc: &Document, i: &RelatedInstruction) -> Task {
    let b = doc.block(&i.block);
    let decision = b.is_some_and(|b| b.content.decision().is_some_and(|d| d.answered()));
    Task {
        id: message_task(&i.message),
        version: ContentVersion::of(&()),
        title: steps::title(&i.text),
        description: i.text.trim().to_owned(),
        selected: true,
        sources: vec![Source {
            block: i.block.clone(),
            heading: b.and_then(|b| b.heading.clone()),
            item: None,
            message: Some(i.message.clone()),
            text: i.text.clone(),
            around: String::new(),
        }],
        decisions: decision.then(|| i.block.clone()).into_iter().collect(),
        instructions: vec![i.clone()],
        depends_on: Vec::new(),
        missing: Vec::new(),
        merged: Vec::new(),
    }
}

fn answered(doc: &Document, out: &Outcome) -> Vec<RelatedDecision> {
    let chosen = out.decisions.iter().filter(|d| d.choice != Choice::None);
    let one = |d: &crate::result::DecisionOutcome| RelatedDecision {
        block: d.block.clone(),
        heading: doc.block(&d.block).and_then(|b| b.heading.clone()),
        question: d.question.clone(),
        choice: d.choice.clone(),
        answer: d.answer.clone(),
    };
    chosen.map(one).collect()
}

/// The tasks of `doc` as it stands, before any edit of the person.
pub fn extract(doc: &Document) -> Plan {
    let out = doc.outcome();
    let all: Vec<Found> = doc.blocks.iter().filter(|b| is_step(b)).map(found).collect();
    let mut tasks: Vec<Task> = all.iter().flat_map(|f| tasks_of(f, doc, &all)).collect();
    let mut unmatched = Vec::new();
    // Questions, suggestions and messages with no kind are in other lists of the outcome: they
    // are no work until the person says so. A withdrawn instruction is none any more.
    for i in out
        .instructions
        .iter()
        .filter(|i| i.state != InstructionState::Withdrawn)
    {
        let place = all.iter().find(|f| f.block.id == i.block).and_then(|f| f.of(doc, i));
        match place.and_then(|id| tasks.iter_mut().find(|t| &t.id == id)) {
            Some(t) => t.instructions.push(related(i)),
            None => unmatched.push(related(i)),
        }
    }
    Plan {
        tasks: tasks.into_iter().map(Task::versioned).collect(),
        decisions: answered(doc, &out),
        unmatched,
        removed: Vec::new(),
    }
}
