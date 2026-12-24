//! Putting back a version and undoing an action, by the window (SPEC §4). [`preview`] writes
//! nothing; [`revert`] makes the preview again under the lock and writes only what the person saw.

use folio_core::{
    Action, ActionKind, Author, Cause, Document, Kept, Kind, Op, Passage, Preview, Reaction, Reason, Revert, Stopped,
    Version,
};

use super::history::{self, Log};
use super::store::{Paths, lock, steady};
use super::{
    Applied, Because, DocFile, Event, EventKind, HostError, POLICY, apply_locked, picks, read, settled, status,
    writable,
};

fn refused(e: impl Into<HostError>) -> Stopped {
    Stopped::Refused(e.into().into_core())
}

/// What `r` would do to the file as it is now.
pub fn preview(file: &DocFile, r: &Revert) -> Result<Preview, Stopped> {
    steady(file, |paths| plan(paths, r)).map(|(_, p)| p)
}

/// Does what the person saw in `seen`, when it still would do that.
pub fn revert(file: &DocFile, r: &Revert, seen: &Preview, now: i64) -> Result<Applied, Stopped> {
    let held = lock(file, now).map_err(refused)?;
    let (op, preview) = plan(held.paths(), r)?;
    if !seen.still(&preview) {
        return Err(Stopped::Moved(Box::new(preview)));
    }
    apply_locked(&held, file, op, &Because::default(), now).map_err(refused)
}

/// An op of the person that may be taken back, before it is done.
pub(super) struct Done {
    kind: Kind,
    /// The blocks that already had to be rewritten for the one it changes.
    owed: Vec<String>,
    /// The blocks that one had to be rewritten for.
    wanted: Vec<String>,
}

impl Done {
    pub fn by(paths: &Paths, doc: &Document, op: &Op) -> Option<Done> {
        let block = match &op.kind {
            _ if op.by != Author::Person => return None,
            Kind::Pick { block, .. } | Kind::Own { block, .. } => Some(block.as_str()),
            Kind::Edit { block, .. } | Kind::Restore { block, .. } => Some(block.as_str()),
            Kind::Accept { suggestion, .. } => doc.suggestion(suggestion).map(|(t, _)| t.block()),
            Kind::CloseThread { .. } => None,
            _ => return None,
        };
        Some(Done {
            owed: block.map(|b| picks::waiting_for(paths, doc, b)).unwrap_or_default(),
            wanted: block.map(|b| picks::wanted_by(paths, doc, b)).unwrap_or_default(),
            kind: op.kind.clone(),
        })
    }

    /// The action, once it is written with these events and the last version `saved`.
    pub fn action(self, before: &Document, after: &Document, log: &[Event], saved: u64, now: i64) -> Option<Action> {
        let mut a = Action::of(before, after, &self.kind)?;
        let mine = match a.kind {
            ActionKind::Pick | ActionKind::Own => EventKind::Pick,
            ActionKind::Edit => EventKind::Edited,
            ActionKind::Restore => EventKind::Restore,
            ActionKind::Close => EventKind::Closed,
            ActionKind::Accept => EventKind::Accepted,
        };
        a.owed(&self.owed);
        a.wanted = self.wanted;
        (a.id, a.at, a.saved) = (log.iter().find(|e| e.event == mine)?.id, now, saved);
        Some(a)
    }
}

fn plan(paths: &Paths, r: &Revert) -> Result<(Op, Preview), Stopped> {
    let file = &paths.file;
    let doc = settled(&read(file).and_then(|p| writable(file, p)).map_err(refused)?);
    let (kind, reactions, kept) = match r {
        Revert::Restore { block, version } => (restore(paths, &doc, block, *version)?, Vec::new(), Vec::new()),
        Revert::Undo(a) => {
            let (reactions, kept) = reactions(paths, &doc, a);
            let action = a.clone();
            let settled = picks::settled_without(paths, &doc, a);
            (Kind::Undo { action, settled }, reactions, kept)
        }
    };
    let op = Op::person(kind);
    let p = folio_core::preview(&doc, op.clone(), &POLICY).map_err(|e| Stopped::by(e, r, &doc))?;
    Ok((op, Preview { reactions, kept, ..p }))
}

fn restore(paths: &Paths, doc: &Document, block: &str, version: u64) -> Result<Kind, Stopped> {
    let log = Log::read(paths).map_err(refused)?;
    let kept = log.version(block, version).and_then(|v| Some((v.cause, v.words?)));
    let (cause, words) = kept.ok_or_else(|| {
        Stopped::Refused(folio_core::Error::Refused {
            rule: "restore.gone",
            message: format!("version {version} of block {block} is not kept any more"),
        })
    })?;
    let b = doc
        .block(block)
        .ok_or_else(|| refused(HostError::NotFound(format!("block {block} does not exist"))))?;
    // It was written for the words these blocks had then; the first one for their first ones.
    let then = if cause == Cause::First { 0 } else { version };
    let other = |id: &&String| match (log.at(id, then), doc.block(id)) {
        (Ok(None), _) => false,
        (Ok(Some(old)), Some(now)) => !same_ground(&old, &Passage::of(now)),
        _ => true,
    };
    Ok(Kind::Restore {
        block: block.to_string(),
        base: b.content_version(),
        words,
        version,
        stale: b.depends_on.iter().filter(other).cloned().collect(),
    })
}

/// A block that depends on these words has the same to follow: of a decision, the answer.
fn same_ground(then: &Passage, now: &Passage) -> bool {
    use folio_core::Body::Decision;
    match (&then.body, &now.body) {
        (Decision(a), Decision(b)) => a.same_choice(&a.choice, b, &b.choice),
        _ => then.reads_as(now),
    }
}

/// What the agent said and did about `a` since. That a reader took its event says nothing.
fn reactions(paths: &Paths, doc: &Document, a: &Action) -> (Vec<Reaction>, Vec<Kept>) {
    let s = status::read(paths);
    let mut out = Vec::new();
    if let Some(p) = s.said_about(&a.block, a.id) {
        out.push(Reaction::Seen);
        if let Some(w) = &p.work {
            out.push(Reaction::Working(w.note.clone()));
        }
        if p.completed.is_some() {
            out.push(Reaction::Finished);
        }
    }
    if let (ActionKind::Close, Some(t)) = (a.kind, &a.thread) {
        let mine = |id: &String| id.split('.').next() == Some(t.to_string().as_str());
        if s.acked.iter().any(|(id, at)| mine(id) && *at >= a.at) {
            out.push(Reaction::Seen);
        }
        let working = s.working.iter().find(|(id, w)| mine(id) && w.at >= a.at);
        out.extend(working.map(|(_, w)| Reaction::Working(w.note.clone())));
    }
    out.extend(a.replies(doc).into_iter().map(Reaction::Replied));
    let mut kept = Vec::new();
    for (block, was) in edited(paths, doc, a) {
        if block != a.block {
            kept.push(Kept {
                now: doc.block(&block).map(Passage::of),
                block: block.clone(),
                was,
            });
        }
        out.push(Reaction::Edited(block));
    }
    (out, kept)
}

/// The blocks the agent changed after `a` because of it, with their words before: the block
/// itself, the ones that depend on it, and the ones whose reason names it.
fn edited(paths: &Paths, doc: &Document, a: &Action) -> Vec<(String, Option<Passage>)> {
    let mut out: Vec<(String, Option<Passage>)> = Vec::new();
    let log = Log::read(paths).ok();
    let since = |v: &Version| v.at >= a.at;
    let depends = |id: &str| doc.block(id).is_some_and(|b| b.depends_on.contains(&a.block));
    let named = |v: &Version| {
        v.reasons.iter().any(|r| match r {
            Reason::Decision { block, .. } => *block == a.block,
            Reason::Instruction(m) => Some(&m.thread) == a.thread.as_ref(),
            Reason::Text(_) => false,
        })
    };
    for (block, v) in log.iter().flat_map(|l| l.after(a.saved)) {
        let linked = block == a.block || depends(block) || named(&v);
        if !linked || !history::agents(&v) || !since(&v) || out.iter().any(|(b, _)| b == block) {
            continue;
        }
        let was = log.as_ref().and_then(|l| l.at(block, v.id - 1).ok().flatten());
        out.push((block.to_string(), was));
    }
    // What the history does not tell: it is not there, or the block is gone.
    for block in a.followed(doc) {
        let told = log.iter().any(|l| l.after(a.saved).any(|(b, _)| b == block));
        let agents = doc.block(&block).is_none_or(|b| b.author == Author::Agent && !told);
        if agents && !out.iter().any(|(b, _)| *b == block) {
            let was = log.as_ref().and_then(|l| l.at(&block, a.saved).ok().flatten());
            out.push((block, was));
        }
    }
    out
}
