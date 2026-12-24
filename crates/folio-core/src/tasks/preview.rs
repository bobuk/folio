//! The preview of the tasks: one value the window draws and `folio tasks --json` prints. It has
//! the tasks in the order they are made (each after those before it, else as in the document),
//! their states at the chosen destination, what holds the creation, and the exact words that
//! would go out.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::privacy::scrub;
use super::send::{Destination, Record, Relations, Report, SentState, TaskState};
use super::{Plan, RelatedDecision, RelatedInstruction, Sent, Task, TaskId};
use crate::model::{ContentVersion, Document};
use crate::result::Choice;

/// Why nothing can be created now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "problem", rename_all = "snake_case")]
pub enum Problem {
    /// Each of these comes after another one of them.
    Cycle { tasks: Vec<TaskId> },
    /// It depends on a block or a task that is not there.
    Dangling { task: TaskId, missing: String },
    /// It depends on a task that is neither sent now nor there already.
    Unselected { task: TaskId, after: TaskId },
}

/// A task that goes before another one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relation {
    pub task: TaskId,
    pub title: String,
}

/// What would go out for one task: these very words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payload {
    pub task: TaskId,
    pub title: String,
    pub body: String,
    /// The tasks before it; in the words of `body` too where the destination has no
    /// relationships.
    pub after: Vec<Relation>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskView {
    #[serde(flatten)]
    pub task: Task,
    /// At the chosen destination.
    pub state: TaskState,
}

/// A task that is at the destination and not in the document any more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Earlier {
    pub id: TaskId,
    pub title: String,
    pub state: TaskState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preview {
    /// The identity of the document in the marks of its tasks.
    pub document: String,
    /// The title of the document as others read it: with no path of this computer.
    #[serde(default)]
    pub title: Option<String>,
    /// The address others can read the document at.
    #[serde(default)]
    pub link: Option<String>,
    /// In the order they are made.
    pub tasks: Vec<TaskView>,
    /// Every decision with an answer; a task names its own by block.
    pub decisions: Vec<RelatedDecision>,
    /// Decisions no task follows, by block.
    pub unmatched_decisions: Vec<String>,
    /// Instructions that belong to no task.
    pub unmatched_instructions: Vec<RelatedInstruction>,
    pub removed: Vec<Task>,
    pub earlier: Vec<Earlier>,
    #[serde(default)]
    pub destination: Option<Destination>,
    #[serde(default)]
    pub report: Option<Report>,
    pub problems: Vec<Problem>,
    /// What the next creation sends, in order.
    pub outgoing: Vec<Payload>,
    /// The version of everything the person approves: the destination, who can read it,
    /// `title` and `outgoing`.
    pub words: ContentVersion,
}

/// The tasks each after those it depends on, else in the order they stand. Those of a circle
/// stand where the document has them.
fn ordered(tasks: Vec<Task>) -> Vec<Task> {
    let all: BTreeSet<TaskId> = tasks.iter().map(|t| t.id.clone()).collect();
    let mut placed: BTreeSet<TaskId> = BTreeSet::new();
    let (mut left, mut out) = (tasks, Vec::new());
    while !left.is_empty() {
        let free = |t: &Task| t.depends_on.iter().all(|d| placed.contains(d) || !all.contains(d));
        let next = left.iter().position(free).unwrap_or(0);
        let t = left.remove(next);
        placed.insert(t.id.clone());
        out.push(t);
    }
    out
}

/// Every task `id` comes after, near and far.
fn before(plan: &[Task], id: &TaskId) -> BTreeSet<TaskId> {
    let deps = |id: &TaskId| plan.iter().find(|t| &t.id == id).map(|t| t.depends_on.clone());
    let mut seen = BTreeSet::new();
    let mut open = deps(id).unwrap_or_default();
    while let Some(d) = open.pop() {
        if seen.insert(d.clone()) {
            open.extend(deps(&d).unwrap_or_default());
        }
    }
    seen
}

fn problems(tasks: &[Task], todo: &BTreeSet<TaskId>, there: &BTreeSet<TaskId>) -> Vec<Problem> {
    let mut out = Vec::new();
    let mut told: BTreeSet<TaskId> = BTreeSet::new();
    for t in tasks.iter().filter(|t| todo.contains(&t.id)) {
        let mine = before(tasks, &t.id);
        if mine.contains(&t.id) && !told.contains(&t.id) {
            let round = |o: &&Task| mine.contains(&o.id) && before(tasks, &o.id).contains(&t.id);
            let circle: Vec<TaskId> = tasks.iter().filter(round).map(|o| o.id.clone()).collect();
            told.extend(circle.iter().cloned());
            out.push(Problem::Cycle { tasks: circle });
        }
        out.extend(t.missing.iter().map(|m| Problem::Dangling {
            task: t.id.clone(),
            missing: m.clone(),
        }));
        let away = t.depends_on.iter().filter(|d| !todo.contains(d) && !there.contains(d));
        out.extend(away.map(|d| Problem::Unselected {
            task: t.id.clone(),
            after: d.clone(),
        }));
    }
    out
}

/// `text` as the rest of a list item: its lines after the first one under the first.
fn under(text: &str) -> String {
    let mut lines = text.trim().lines();
    let first = lines.next().unwrap_or_default().to_owned();
    lines.fold(first, |s, l| match l.trim().is_empty() {
        true => s + "\n",
        false => s + "\n  " + l,
    })
}

/// The words of one task for a destination, without its mark. The labels are English in every
/// window: they go to others, and `folio tasks --json` must show the same.
fn body(t: &Task, plan: &Plan, title: Option<&str>, link: Option<&str>, after: Option<&[Relation]>) -> String {
    let mut parts = vec![t.description.trim().to_owned()];
    let mut around: Vec<&str> = t.sources.iter().map(|s| s.around.trim()).collect();
    around.dedup();
    around.retain(|a| !a.is_empty());
    if !around.is_empty() {
        parts.push(format!("**Context**\n\n{}", around.join("\n\n")));
    }
    let mut list = |label: &str, items: Vec<String>| {
        if !items.is_empty() {
            let items: Vec<String> = items.iter().map(|i| format!("- {}", under(i))).collect();
            parts.push(format!("**{label}**\n\n{}", items.join("\n")));
        }
    };
    let decision = |d: &RelatedDecision| {
        let label = match &d.choice {
            Choice::Option { label, .. } => format!("{label}) "),
            _ => String::new(),
        };
        format!("{}\n\n→ {label}{}", d.question.trim(), d.answer.trim())
    };
    let mine = plan.decisions.iter().filter(|d| t.decisions.contains(&d.block));
    list("Decisions", mine.map(decision).collect());
    // Its own message is the description already; one that is over is no work.
    let own = |i: &RelatedInstruction| t.sources.iter().any(|s| s.message.as_ref() == Some(&i.message));
    let open = t.instructions.iter().filter(|i| i.remaining && !own(i));
    let words = |i: &RelatedInstruction| match i.quote.trim() {
        "" => i.text.trim().to_owned(),
        q => format!("«{q}»: {}", i.text.trim()),
    };
    list("Instructions", open.map(words).collect());
    let after = after.unwrap_or_default();
    list("After", after.iter().map(|r| r.title.clone()).collect());
    let mut places = Vec::new();
    for s in &t.sources {
        let mut p = format!("`#{}`", s.block);
        if let Some(n) = s.item {
            p.push_str(&format!(", item {n}"));
        }
        if let Some(m) = &s.message {
            p.push_str(&format!(", message {m}"));
        }
        if !places.contains(&p) {
            places.push(p);
        }
    }
    let name = title.unwrap_or("a folio document");
    let from = match link {
        Some(url) => format!("[{}](<{url}>)", name.replace(['[', ']'], "")),
        None => name.to_owned(),
    };
    parts.push(format!("Source: {from}, {}", places.join("; ")));
    parts.retain(|p| !p.trim().is_empty());
    parts.join("\n\n")
}

fn state(sent: Option<&Sent>, live: bool, now: Option<&Payload>) -> TaskState {
    match sent.map(|s| (s, &s.state)) {
        None => TaskState::New,
        Some((_, SentState::Sending { error: None })) if live => TaskState::Sending,
        Some((_, SentState::Sending { error })) => TaskState::Unresolved { error: error.clone() },
        Some((_, SentState::Failed { error })) => TaskState::Failed { error: error.clone() },
        Some((s, SentState::Created(made))) => TaskState::Created {
            made: made.clone(),
            changed: now.is_some_and(|p| words_of(p) != s.words),
        },
    }
}

/// The version of the words of one task: what [`Sent::words`] keeps.
pub fn words_of(p: &Payload) -> ContentVersion {
    ContentVersion::of(&(&p.title, &p.body, p.after.iter().map(|r| &r.task).collect::<Vec<_>>()))
}

/// An address in the front matter that others can open (`url: https://…`).
fn own_link(doc: &Document) -> Option<String> {
    let url = doc.meta.extra.get("url")?.as_str()?;
    super::edit::address(url).ok()
}

impl Preview {
    /// The preview of `doc` with what the host keeps in `record`. `roots` are the folders of the
    /// project, whose paths go out relative ([`scrub`]); `live`: somebody sends right now.
    pub fn of(doc: &Document, record: &Record, roots: &[String], live: bool) -> Preview {
        let mut plan = record.edits.over(doc);
        plan.tasks = ordered(std::mem::take(&mut plan.tasks));
        let to = record.destination.as_ref();
        let sent = |t: &Task| Some(record.sent_to(to?, t)?.1);
        let made = |t: &Task| sent(t).is_some_and(|s| matches!(s.state, SentState::Created(_)));
        let ids = |f: &dyn Fn(&Task) -> bool| -> BTreeSet<TaskId> {
            plan.tasks.iter().filter(|t| f(t)).map(|t| t.id.clone()).collect()
        };
        let there = ids(&made);
        let todo = ids(&|t| t.selected && !made(t));

        let title = doc.meta.title.as_deref().map(|t| scrub(t, roots));
        let link = record.edits.link.clone().or_else(|| own_link(doc));
        let native = record.report.as_ref().is_some_and(|r| r.relations == Relations::Native);
        let payload = |t: &Task| {
            let name = |d: &TaskId| {
                let t = plan.task(d)?;
                Some(Relation {
                    task: d.clone(),
                    title: scrub(&t.title, roots),
                })
            };
            let after: Vec<Relation> = t.depends_on.iter().filter_map(name).collect();
            let words = (!native).then_some(after.as_slice());
            let body = scrub(&body(t, &plan, title.as_deref(), link.as_deref(), words), roots);
            Payload {
                task: t.id.clone(),
                title: scrub(&t.title, roots),
                body: format!("{body}\n\n{}", record.mark(t)),
                after,
            }
        };
        let payloads: Vec<Payload> = plan.tasks.iter().map(payload).collect();

        let mut tasks: Vec<TaskView> = Vec::new();
        for (t, p) in plan.tasks.iter().zip(&payloads) {
            let mut state = state(sent(t), live, Some(p));
            let stuck = |v: &&TaskView| {
                let held = matches!(
                    v.state,
                    TaskState::Failed { .. } | TaskState::Unresolved { .. } | TaskState::Blocked { .. }
                );
                held && t.depends_on.contains(&v.task.id)
            };
            let by: Vec<TaskId> = tasks.iter().filter(stuck).map(|v| v.task.id.clone()).collect();
            if state == TaskState::New && t.selected && !by.is_empty() {
                state = TaskState::Blocked { by };
            }
            tasks.push(TaskView { task: t.clone(), state });
        }
        let known = |id: &TaskId, s: &Sent| {
            let mut all = plan.tasks.iter().chain(&plan.removed);
            all.any(|t| t.covers().any(|c| c == id || s.merged.contains(c)))
        };
        let there_now = to.and_then(|d| record.sent.get(&d.key())).into_iter().flatten();
        let earlier = there_now
            .filter(|(id, s)| !known(id, s) && !matches!(s.state, SentState::Failed { .. }))
            .map(|(id, s)| Earlier {
                id: id.clone(),
                title: s.title.clone(),
                state: self::state(Some(s), live, None),
            })
            .collect();
        let outgoing: Vec<Payload> = payloads.into_iter().filter(|p| todo.contains(&p.task)).collect();
        let exposed = record.report.as_ref().and_then(|r| r.visibility);
        let words = ContentVersion::of(&(to.map(Destination::key), exposed, native, &title, &outgoing));
        Preview {
            document: record.document.clone(),
            title,
            link,
            problems: problems(&plan.tasks, &todo, &there),
            unmatched_decisions: plan.loose_decisions().map(|d| d.block.clone()).collect(),
            decisions: plan.decisions,
            unmatched_instructions: plan.unmatched,
            removed: plan.removed,
            tasks,
            earlier,
            destination: record.destination.clone(),
            report: record.report.clone(),
            outgoing,
            words,
        }
    }

    pub fn task(&self, id: &TaskId) -> Option<&TaskView> {
        self.tasks.iter().find(|t| &t.task.id == id)
    }

    /// The tasks that come after `id`: the links a removal takes away.
    pub fn followers(&self, id: &TaskId) -> Vec<TaskId> {
        let after = self.tasks.iter().filter(|t| t.task.depends_on.contains(id));
        after.map(|t| t.task.id.clone()).collect()
    }

    /// The person may create: there is something to send, a place that takes it, and no problem.
    pub fn ready(&self) -> bool {
        let open = self.report.as_ref().is_some_and(|r| r.unavailable.is_none());
        self.destination.is_some() && open && self.problems.is_empty() && !self.outgoing.is_empty()
    }
}
