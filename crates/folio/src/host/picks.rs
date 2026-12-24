//! What the agent does about the person's choices (SPEC §5). The current choice of a
//! decision is its last event in the log that says one ([`Event::decides`]): a `pick`, a `restore`
//! or an `undo`, after which it may have none; the agent's record of it is in the status
//! file ([`Progress`]) and counts only for that event, so a new choice starts from nothing.
//!
//! A block marked `rewrite` may owe it to several choices. The status keeps which
//! ([`Status::rewrites`]), so finishing one choice takes the mark only when no other asks.

use std::collections::BTreeSet;
use std::path::Path;

use folio_core::{Action, ActionKind, Author, Block, Document, Kind, Op, Passage};

use super::events::{self, Event, EventKind};
use super::status::{self, FRESH, Progress, Status, Work};
use super::store::{self, Lock, Paths};
use super::{Because, HostError, Me, Result, apply_locked, document, owner, read};

/// The cause of a `rewrite` mark folio did not see made (typed in the file). No block has it
/// as an id; only a revision takes such a mark.
const UNKNOWN: &str = "?";

/// The person's current choice of each decision, by event id.
pub fn current<'a>(doc: &Document, log: &'a [Event]) -> Vec<&'a Event> {
    let mut out: Vec<&Event> = doc
        .blocks
        .iter()
        .filter(|b| b.content.decision().is_some())
        .filter_map(|b| last_choice(log, &b.id).filter(|e| stands(b, e)))
        .collect();
    out.sort_by_key(|e| e.id);
    out
}

/// `e`, the last choice event of `b`, still says what the choice is. A pick does while the
/// answer is the person's; a way back also when it left none.
fn stands(b: &Block, e: &Event) -> bool {
    e.event != EventKind::Pick || chosen_by_person(b)
}

pub(crate) fn chosen_by_person(b: &Block) -> bool {
    b.content
        .decision()
        .is_some_and(|d| d.answered() && d.decided_by == Author::Person)
}

fn last_choice<'a>(log: &'a [Event], block: &str) -> Option<&'a Event> {
    log.iter()
        .rev()
        .find(|e| e.decides() && e.block.as_deref() == Some(block))
}

fn record<'a>(s: &'a Status, e: &Event) -> Option<&'a Progress> {
    s.progress(e.block.as_deref()?, e.id)
}

/// Current choices the agent has not completed; none in a done document.
pub fn unfinished(doc: &Document, log: &[Event], s: &Status) -> Vec<Event> {
    if doc.done() {
        return Vec::new();
    }
    current(doc, log)
        .into_iter()
        .filter(|e| record(s, e).is_none_or(|p| p.completed.is_none()))
        .cloned()
        .collect()
}

/// The unfinished choices nobody works on now: never acknowledged, or with no word from the
/// agent for two minutes.
pub fn owed(doc: &Document, log: &[Event], s: &Status, now: i64) -> Vec<Event> {
    let mut out = unfinished(doc, log, s);
    out.retain(|e| {
        record(s, e).is_none_or(|p| {
            let last = p.work.as_ref().map_or(p.acked, |w| w.at).max(p.acked);
            now - last >= FRESH
        })
    });
    out
}

/// Blocks that still must be rewritten because of `decision`.
pub fn needs(doc: &Document, s: &Status, decision: &str) -> Vec<String> {
    doc.blocks
        .iter()
        .filter(|b| b.rewrite && s.rewrites.get(&b.id).is_some_and(|c| c.contains(decision)))
        .map(|b| b.id.clone())
        .collect()
}

/// Why `b` is marked: as the status says; with no record, every block it depends on that the
/// log saw changed and no completion settled.
fn causes(b: &Block, s: &Status, log: &[Event]) -> BTreeSet<String> {
    if !b.rewrite {
        return BTreeSet::new();
    }
    if let Some(c) = s.rewrites.get(&b.id) {
        return c.clone();
    }
    let changed = |d: &str| {
        log.iter().any(|e| {
            e.block.as_deref() == Some(d)
                && (e.decides() || matches!(e.event, EventKind::Edited | EventKind::Accepted | EventKind::Undo))
        })
    };
    let settled = |d: &str| last_choice(log, d).is_some_and(|e| record(s, e).is_some_and(|p| p.completed.is_some()));
    let found: BTreeSet<String> = b
        .depends_on
        .iter()
        .filter(|d| changed(d) && !settled(d))
        .cloned()
        .collect();
    if found.is_empty() {
        BTreeSet::from([UNKNOWN.to_string()])
    } else {
        found
    }
}

/// What an op means for the agent's status, read before the op is applied.
pub(super) struct Effect {
    by: Author,
    /// The block whose change marks the ones that depend on it.
    changed: Option<String>,
    /// The block whose words the op writes anew, or takes out.
    rewritten: Option<String>,
    /// The agent's call about one event or block.
    addressed: bool,
    back: Option<Back>,
}

/// The op goes back on something: its one event says so, whatever changed with it.
enum Back {
    Restore {
        block: String,
        version: u64,
        /// The blocks whose change asks to rewrite the restored one.
        stale: Vec<String>,
    },
    Undo {
        action: Box<Action>,
        /// Blocks the action alone gave something to do.
        free: Vec<String>,
    },
}

impl Back {
    fn of(doc: &Document, kind: &Kind) -> Option<Back> {
        match kind {
            Kind::Restore {
                block, version, stale, ..
            } => Some(Back::Restore {
                block: block.clone(),
                version: *version,
                stale: stale.clone(),
            }),
            Kind::Undo { action, .. } => Some(Back::Undo {
                action: action.clone(),
                free: action.free(doc),
            }),
            _ => None,
        }
    }

    /// None for a restore that wrote nothing: the file had another version.
    fn event(&self, before: &Document, after: &Document, at: i64) -> Option<Event> {
        let (kind, block) = match self {
            Back::Restore { block, .. } => (EventKind::Restore, block),
            Back::Undo { action, .. } => (EventKind::Undo, &action.block),
        };
        let mut e = Event::new(kind, at).on_block(after, block);
        match self {
            Back::Restore { version, .. } => {
                let words = |d: &Document| d.block(block).map(Passage::of);
                if words(before) == words(after) {
                    return None;
                }
                e.action = Some(ActionKind::Restore);
                e.entry = Some(*version);
            }
            Back::Undo { action, .. } => {
                e.action = Some(action.kind);
                e.undoes = Some(action.id);
                e.thread.clone_from(&action.thread);
                e.suggestion.clone_from(&action.suggestion);
                e.entry = action.version;
            }
        }
        Some(e)
    }
}

/// The blocks marked because `block` changed.
pub(super) fn waiting_for(paths: &Paths, doc: &Document, block: &str) -> Vec<String> {
    let (s, log) = (status::read(paths), events::read(&paths.events()));
    let all = doc.blocks.iter().filter(|b| causes(b, &s, &log).contains(block));
    all.map(|b| b.id.clone()).collect()
}

/// The blocks whose change asks to rewrite `block`.
pub(super) fn wanted_by(paths: &Paths, doc: &Document, block: &str) -> Vec<String> {
    let (s, log) = (status::read(paths), events::read(&paths.events()));
    let why = doc.block(block).map(|b| causes(b, &s, &log)).unwrap_or_default();
    why.into_iter().collect()
}

/// The blocks that need no rewrite once `a` is undone: it alone asked for one.
pub(super) fn settled_without(paths: &Paths, doc: &Document, a: &Action) -> Vec<String> {
    let (s, log) = (status::read(paths), events::read(&paths.events()));
    let only = |id: &str, by: &[String]| {
        let why = doc.block(id).map(|b| causes(b, &s, &log));
        why.is_some_and(|all| all.iter().all(|c| by.contains(c)))
    };
    let mut out = a.free(doc);
    out.retain(|id| only(id, std::slice::from_ref(&a.block)));
    if !a.gave.is_empty() && only(&a.block, &a.gave) {
        out.push(a.block.clone());
    }
    out
}

impl Effect {
    pub fn of(doc: &Document, op: &Op) -> Effect {
        let accepted = |id| doc.suggestion(id).map(|(t, _)| t.block().to_string());
        let (changed, rewritten) = match &op.kind {
            Kind::Pick { block, .. } | Kind::Own { block, .. } => (Some(block.clone()), None),
            Kind::Edit { block, .. } | Kind::Restore { block, .. } => (Some(block.clone()), Some(block.clone())),
            Kind::Accept { suggestion, .. } => (accepted(suggestion), accepted(suggestion)),
            Kind::Revise { block, .. } | Kind::Remove { block, .. } => (None, Some(block.clone())),
            _ => (None, None),
        };
        let kind = matches!(
            op.kind,
            Kind::Answer { .. }
                | Kind::Suggest { .. }
                | Kind::Revise { .. }
                | Kind::Remove { .. }
                | Kind::Settle { .. }
                | Kind::Report { .. }
        );
        Effect {
            by: op.by,
            changed,
            rewritten,
            addressed: kind && op.by == Author::Agent,
            back: Back::of(doc, &op.kind),
        }
    }

    /// Logs what the person did between `before` and `after`, and brings the status after it.
    /// `marks`: the op marked the blocks that depend on the one it changed.
    pub fn record(
        &self,
        held: &Lock,
        paths: &Paths,
        (before, after): (&Document, &Document),
        marks: bool,
        now: i64,
    ) -> Result<Vec<Event>> {
        let log = events::read(&paths.events());
        let mut s = status::read(paths);
        self.follow(&mut s, (before, after), marks, &log, now);
        let mut found = match &self.back {
            Some(back) => back.event(before, after, now).into_iter().collect(),
            None => events::of_change(before, after, self.by, now),
        };
        for e in found.iter_mut() {
            let block = e.block.clone().unwrap_or_default();
            // A thread that opens again changes no words and no choice.
            let changes = e.event == EventKind::Undo && e.action != Some(ActionKind::Close);
            if e.decides() || changes {
                e.rewrite = needs(after, &s, &block);
            }
            if e.decides() {
                s.choose_again(&block);
            }
        }
        s.start_again(&found);
        let logged = events::append(&paths.events(), found)?;
        status::update(held, paths, |old| *old = s)?;
        Ok(logged)
    }

    fn follow(&self, s: &mut Status, (before, after): (&Document, &Document), marks: bool, log: &[Event], now: i64) {
        if let Some(changed) = self.changed.as_ref().filter(|_| marks) {
            for b in after
                .blocks
                .iter()
                .filter(|b| b.rewrite && b.depends_on.contains(changed))
            {
                let mut why = before.block(&b.id).map(|o| causes(o, s, log)).unwrap_or_default();
                why.insert(changed.clone());
                s.rewrites.insert(b.id.clone(), why);
            }
        }
        match &self.back {
            Some(Back::Undo { action, free }) if action.kind != ActionKind::Close => {
                let on = |b: &&Block| marks && b.rewrite && b.depends_on.contains(&action.block);
                for b in after.blocks.iter().filter(on) {
                    let mut why = before.block(&b.id).map(|o| causes(o, s, log)).unwrap_or_default();
                    if free.contains(&b.id) {
                        why.remove(&action.block);
                    } else {
                        why.insert(action.block.clone());
                    }
                    s.rewrites.insert(b.id.clone(), why);
                }
                let own = before.block(&action.block).map(|o| causes(o, s, log));
                let mut own = own.unwrap_or_default();
                own.retain(|c| !action.gave.contains(c));
                own.extend(action.wanted.iter().cloned());
                if !own.is_empty() {
                    s.rewrites.insert(action.block.clone(), own);
                }
            }
            Some(Back::Restore { block, stale, .. }) if !stale.is_empty() => {
                s.rewrites.insert(block.clone(), stale.iter().cloned().collect());
            }
            _ => {}
        }
        s.rewrites.retain(|id, _| after.block(id).is_some_and(|b| b.rewrite));
        if let Some(block) = &self.rewritten
            && after.block(block).is_none_or(|b| !b.rewrite)
        {
            for p in s.picks.values_mut() {
                let Some(w) = p.work.as_mut().filter(|w| w.blocks.contains(block)) else {
                    continue;
                };
                w.blocks.retain(|b| b != block);
                if self.by == Author::Agent {
                    w.at = now;
                }
                if w.blocks.is_empty() {
                    p.work = None;
                }
            }
        }
        let open: BTreeSet<String> = events::pending(after).iter().map(|p| p.message.to_string()).collect();
        s.acked.retain(|m, _| open.contains(m));
        s.working.retain(|m, _| open.contains(m));
        if self.addressed {
            s.active = Some(now);
        }
    }
}

/// What the agent says about a choice.
#[derive(Clone, Debug, Default)]
pub struct Said<'a> {
    /// The blocks it rewrites now; none keeps the ones it named before.
    pub rewrite: &'a [String],
    pub note: Option<&'a str>,
    /// It finished with the choice, whether or not a text changed.
    pub complete: bool,
}

/// `folio working --block BLOCK --event EVENT`: the agent saw the person's choice, says what
/// it rewrites, or finishes. Refused with nothing written when the event is not the current
/// choice of the decision, or a block does not depend on it. A repeat changes nothing but the
/// time; after completion nothing at all.
pub fn working(file: &Path, block: &str, event: u64, said: &Said, now: i64) -> Result<()> {
    working_as(&Me::default(), file, block, event, said, now)
}

/// [`working`] for `me`; refused while another agent answers the document.
pub fn working_as(me: &Me, file: &Path, block: &str, event: u64, said: &Said, now: i64) -> Result<()> {
    let paths = Paths::of(file);
    read(file)?;
    let held = store::lock(&paths)?;
    owner::speaks(me, &paths, &status::read(&paths))?;
    let doc = document(file)?;
    let log = events::read(&paths.events());
    check(&doc, &log, block, event, said.rewrite)?;
    let s = status::read(&paths);
    if s.progress(block, event).is_some_and(|p| p.completed.is_some()) {
        return Ok(());
    }
    if said.complete {
        return complete(&held, file, (&doc, &log), block, event, now);
    }
    status::update(&held, &paths, |s| {
        let old = s.progress(block, event).cloned();
        let was = old.as_ref().and_then(|p| p.work.clone());
        let mut blocks: Vec<String> = Vec::new();
        for b in said.rewrite {
            if !blocks.contains(b) {
                blocks.push(b.clone());
            }
        }
        if blocks.is_empty() {
            blocks = was.as_ref().map(|w| w.blocks.clone()).unwrap_or_default();
        }
        let note = said
            .note
            .map(str::to_string)
            .or(was.map(|w| w.note))
            .unwrap_or_default();
        s.picks.insert(
            block.to_string(),
            Progress {
                event,
                acked: old.map_or(now, |p| p.acked),
                work: Some(Work { blocks, note, at: now }),
                completed: None,
            },
        );
        s.active = Some(now);
    })?;
    Ok(())
}

/// Takes the choice off the causes of every block it marked; a block with no other cause is
/// not to be rewritten any more.
fn complete(
    held: &Lock,
    file: &Path,
    (doc, log): (&Document, &[Event]),
    block: &str,
    event: u64,
    now: i64,
) -> Result<()> {
    let paths = &Paths::of(file);
    let s = status::read(paths);
    let mut settled = Vec::new();
    let mut kept = Vec::new();
    for b in doc
        .blocks
        .iter()
        .filter(|b| b.rewrite && b.depends_on.iter().any(|d| d == block))
    {
        let mut why = causes(b, &s, log);
        if !why.remove(block) {
            continue;
        }
        if why.is_empty() {
            settled.push(b.id.clone());
        } else {
            kept.push((b.id.clone(), why));
        }
    }
    if !settled.is_empty() {
        let op = Op::agent(Kind::Settle {
            decision: block.to_string(),
            blocks: settled,
        });
        apply_locked(held, file, op, &Because::default(), now)?;
    }
    status::update(held, paths, |s| {
        s.rewrites.extend(kept);
        let acked = s.progress(block, event).map_or(now, |p| p.acked);
        s.picks.insert(
            block.to_string(),
            Progress {
                event,
                acked,
                work: None,
                completed: Some(now),
            },
        );
        s.active = Some(now);
    })?;
    Ok(())
}

fn check(doc: &Document, log: &[Event], block: &str, event: u64, rewrite: &[String]) -> Result<()> {
    if doc.done() {
        return Err(HostError::Done(Box::new(doc.outcome())));
    }
    let find = |id: &str| {
        doc.block(id)
            .ok_or_else(|| HostError::NotFound(format!("block {id} does not exist")))
    };
    let b = find(block)?;
    if b.content.decision().is_none() {
        return Err(HostError::Refused(format!("block {block} is text, not a decision")));
    }
    let e = log
        .iter()
        .find(|e| e.id == event)
        .ok_or_else(|| HostError::NotFound(format!("event {event} does not exist")))?;
    if !e.decides() || e.block.as_deref() != Some(block) {
        return Err(HostError::Refused(format!("event {event} is not a choice of {block}")));
    }
    if let Some(last) = last_choice(log, block).filter(|l| l.id != event) {
        return Err(HostError::Superseded(format!(
            "event {event} is an older choice of {block}; the current one is event {}",
            last.id
        )));
    }
    if !stands(b, e) {
        return Err(HostError::Superseded(format!(
            "event {event} is no longer the choice of {block}"
        )));
    }
    for id in rewrite {
        if !find(id)?.depends_on.iter().any(|d| d == block) {
            return Err(HostError::Refused(format!("block {id} does not depend on {block}")));
        }
    }
    Ok(())
}
