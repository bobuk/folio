//! The person's changes over the tasks of a document. They are kept apart from the document and
//! laid over what [`extract`] gives each time, so words nobody edited follow the document. Every
//! edit says what the person saw; when that is not so any more, it is refused.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::extract::{extract, message_task, of_instruction};
use super::{Plan, Task, TaskId, steps};
use crate::model::{ContentVersion, Document, MessageId};

/// What the person changed in one task; `None`: as the document has it.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Changed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decisions: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Vec<TaskId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
}

/// Every change of the person.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Edits {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tasks: BTreeMap<TaskId, Changed>,
    /// Each merged task and the one it went into.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub merged: BTreeMap<TaskId, TaskId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub removed: BTreeSet<TaskId>,
    /// Instructions made tasks of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub taken: Vec<MessageId>,
    /// Where others can read the document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// One change of the person. `base` is the [`Task::version`] they saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Words {
        task: TaskId,
        base: ContentVersion,
        title: String,
        description: String,
    },
    /// The decisions it follows, by block.
    Decisions {
        task: TaskId,
        base: ContentVersion,
        decisions: Vec<String>,
    },
    /// The tasks before it; dependencies that lead nowhere go away.
    After {
        task: TaskId,
        base: ContentVersion,
        after: Vec<TaskId>,
    },
    Select {
        task: TaskId,
        selected: bool,
    },
    /// `from` goes into `into`: its words, sources, decisions, instructions and edges.
    Merge {
        into: TaskId,
        from: TaskId,
    },
    /// Takes the task out, with the edges of the tasks after it. `links` are the ones the person
    /// was shown ([`Plan::followers`]).
    Remove {
        task: TaskId,
        links: Vec<TaskId>,
    },
    /// Brings a removed task back with its edges.
    Restore {
        task: TaskId,
    },
    /// Makes an instruction that is no task's words a task of its own.
    Take {
        message: MessageId,
    },
    /// The address of the document for others; `None`: there is none.
    Link {
        url: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("there is no task or instruction {0}")]
    Unknown(String),
    #[error("task {0} changed since you saw it")]
    Stale(TaskId),
    #[error("other tasks depend on {0} now; look at the links again")]
    Links(TaskId),
    #[error("task {0} was sent already, or may have been: it can be neither merged nor removed")]
    Sent(TaskId),
    #[error("a task needs a title")]
    Untitled,
    #[error("{0} is not an http or https address that others can open")]
    Address(String),
    #[error("tasks are being sent now")]
    Sending,
    /// The host could not keep it, in its own words.
    #[error("{0}")]
    Kept(String),
}

impl EditError {
    /// The key of the refusal for the window's words.
    pub fn rule(&self) -> &'static str {
        match self {
            EditError::Unknown(_) => "task_gone",
            EditError::Stale(_) => "task_stale",
            EditError::Links(_) => "task_links",
            EditError::Sent(_) => "task_sent",
            EditError::Untitled => "task_untitled",
            EditError::Address(_) => "task_address",
            EditError::Sending => "task_sending",
            EditError::Kept(_) => "task_kept",
        }
    }
}

/// An address others can open: `http` or `https`, a host, and no name or password in it.
pub fn address(url: &str) -> Result<String, EditError> {
    let url = url.trim();
    let bad = || EditError::Address(url.to_owned());
    let lower = url.to_ascii_lowercase();
    let at = ["https://", "http://"].iter().find(|s| lower.starts_with(**s));
    let rest = &url[at.ok_or_else(bad)?.len()..];
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let odd = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '`' | '\\');
    let name = host.split(':').next().unwrap_or_default().to_ascii_lowercase();
    let near = matches!(name.as_str(), "" | "localhost" | "127.0.0.1" | "[") || name.ends_with(".local");
    if near || host.contains('@') || url.contains(odd) {
        return Err(bad());
    }
    Ok(url.to_owned())
}

/// Adds what is not there yet, in order.
fn join<T: PartialEq + Clone>(to: &mut Vec<T>, more: &[T]) {
    for x in more {
        if !to.contains(x) {
            to.push(x.clone());
        }
    }
}

impl Edits {
    /// The task `id` is in now, through every merge.
    fn root(&self, id: &TaskId) -> TaskId {
        let mut at = id;
        // No longer than the list: a circle in a file edited by hand ends too.
        for _ in 0..self.merged.len() {
            match self.merged.get(at) {
                Some(into) => at = into,
                None => break,
            }
        }
        at.clone()
    }

    /// The tasks of `doc` with these changes over them.
    pub fn over(&self, doc: &Document) -> Plan {
        let mut plan = extract(doc);
        for m in &self.taken {
            if let Some(at) = plan.unmatched.iter().position(|i| &i.message == m) {
                let i = plan.unmatched.remove(at);
                plan.tasks.push(of_instruction(doc, &i));
            } else if let Some(i) = plan
                .tasks
                .iter()
                .flat_map(|t| &t.instructions)
                .find(|i| &i.message == m)
            {
                let i = i.clone();
                plan.tasks.push(of_instruction(doc, &i));
            }
        }
        let known: BTreeSet<TaskId> = plan.tasks.iter().map(|t| t.id.clone()).collect();
        let lead = |id: &TaskId| Some(self.root(id)).filter(|r| known.contains(r));
        let goes = |t: &Task| lead(&t.id).is_some_and(|r| r != t.id);
        let (gone, mut tasks): (Vec<Task>, Vec<Task>) = plan.tasks.into_iter().partition(goes);
        for g in gone {
            let into = lead(&g.id);
            let Some(t) = tasks.iter_mut().find(|t| Some(&t.id) == into.as_ref()) else {
                continue;
            };
            t.merged.push(g.id.clone());
            join(&mut t.sources, &g.sources);
            join(&mut t.instructions, &g.instructions);
            join(&mut t.decisions, &g.decisions);
            join(&mut t.depends_on, &g.depends_on);
            join(&mut t.missing, &g.missing);
        }
        for t in &mut tasks {
            if let Some(c) = self.tasks.get(&t.id) {
                c.lay_over(t);
            }
            let (mut after, mut missing) = (Vec::new(), std::mem::take(&mut t.missing));
            for d in &t.depends_on {
                match lead(d) {
                    Some(r) if r == t.id => {}
                    Some(r) => join(&mut after, &[r]),
                    None => join(&mut missing, &[d.to_string()]),
                }
            }
            after.retain(|d| !self.removed.contains(d));
            (t.depends_on, t.missing) = (after, missing);
            t.decisions
                .retain(|d| plan.decisions.iter().any(|known| known.block == *d));
        }
        let (removed, tasks): (Vec<Task>, Vec<Task>) = tasks.into_iter().partition(|t| self.removed.contains(&t.id));
        Plan {
            tasks: tasks.into_iter().map(Task::versioned).collect(),
            removed: removed.into_iter().map(Task::versioned).collect(),
            ..plan
        }
    }

    /// These changes with one more. `sent` says that a task was sent, or may have been.
    pub fn with(&self, doc: &Document, edit: &Edit, sent: impl Fn(&Task) -> bool) -> Result<Edits, EditError> {
        let plan = self.over(doc);
        let find = |id: &TaskId| plan.task(id).ok_or_else(|| EditError::Unknown(id.to_string()));
        let fresh = |id: &TaskId, base: &ContentVersion| match find(id)? {
            t if t.version == *base => Ok(t),
            t => Err(EditError::Stale(t.id.clone())),
        };
        let unsent = |t: &Task| match sent(t) {
            true => Err(EditError::Sent(t.id.clone())),
            false => Ok(()),
        };
        let mut new = self.clone();
        match edit {
            Edit::Words {
                task,
                base,
                title,
                description,
            } => {
                let t = fresh(task, base)?;
                // One line, whole: the person may want it longer than folio makes it.
                let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
                if title.is_empty() {
                    return Err(EditError::Untitled);
                }
                let c = new.tasks.entry(task.clone()).or_default();
                if title != t.title {
                    c.title = Some(title);
                }
                if description.trim() != t.description {
                    c.description = Some(description.trim().to_owned());
                }
            }
            Edit::Decisions { task, base, decisions } => {
                fresh(task, base)?;
                if let Some(d) = decisions
                    .iter()
                    .find(|d| !plan.decisions.iter().any(|k| k.block == **d))
                {
                    return Err(EditError::Unknown(d.clone()));
                }
                new.tasks.entry(task.clone()).or_default().decisions = Some(decisions.clone());
            }
            Edit::After { task, base, after } => {
                fresh(task, base)?;
                after.iter().try_for_each(|a| find(a).map(|_| ()))?;
                let c = new.tasks.entry(task.clone()).or_default();
                c.after = Some(after.iter().filter(|a| *a != task).cloned().collect());
                c.missing = Some(Vec::new());
            }
            Edit::Select { task, selected } => {
                find(task)?;
                new.tasks.entry(task.clone()).or_default().selected = Some(*selected);
            }
            Edit::Merge { into, from } => {
                let (a, b) = (find(into)?, find(from)?);
                if a.id == b.id {
                    return Err(EditError::Unknown(from.to_string()));
                }
                unsent(a)?;
                unsent(b)?;
                let (mut decisions, mut after, mut missing) =
                    (a.decisions.clone(), a.depends_on.clone(), a.missing.clone());
                join(&mut decisions, &b.decisions);
                join(&mut after, &b.depends_on);
                join(&mut missing, &b.missing);
                after.retain(|x| x != into && x != from);
                let words = [a.description.as_str(), b.description.as_str()];
                let c = Changed {
                    title: Some(a.title.clone()),
                    description: Some(words.join("\n\n").trim().to_owned()),
                    decisions: Some(decisions),
                    after: Some(after),
                    missing: Some(missing),
                    selected: Some(a.selected || b.selected),
                };
                new.tasks.insert(into.clone(), c);
                new.tasks.remove(from);
                new.merged.insert(from.clone(), into.clone());
            }
            Edit::Remove { task, links } => {
                let t = find(task)?;
                unsent(t)?;
                let seen: BTreeSet<&TaskId> = links.iter().collect();
                if plan.followers(task).iter().collect::<BTreeSet<_>>() != seen {
                    return Err(EditError::Links(task.clone()));
                }
                new.removed.insert(task.clone());
            }
            Edit::Restore { task } => {
                if !new.removed.remove(task) {
                    return Err(EditError::Unknown(task.to_string()));
                }
            }
            Edit::Take { message } => {
                let mut all = plan.tasks.iter().flat_map(|t| &t.instructions).chain(&plan.unmatched);
                let there = all.any(|i| &i.message == message);
                if !there || plan.task(&message_task(message)).is_some() || new.taken.contains(message) {
                    return Err(EditError::Unknown(message.to_string()));
                }
                new.taken.push(message.clone());
            }
            Edit::Link { url } => new.link = url.as_deref().map(address).transpose()?,
        }
        Ok(new)
    }
}

impl Changed {
    fn lay_over(&self, t: &mut Task) {
        if let Some(title) = &self.title {
            t.title = title.clone();
        }
        if let Some(d) = &self.description {
            t.description = d.clone();
        }
        if let Some(d) = &self.decisions {
            t.decisions = d.clone();
        }
        if let Some(a) = &self.after {
            t.depends_on = a.clone();
        }
        if let Some(m) = &self.missing {
            t.missing = m.clone();
        }
        if let Some(on) = self.selected {
            t.selected = on;
        }
    }
}

/// The title a new text would get, for a field that shows it.
pub fn title_of(text: &str) -> String {
    steps::title(text)
}
