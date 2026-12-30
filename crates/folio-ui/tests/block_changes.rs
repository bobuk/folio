//! What the agent changed since the person read it, in the window over a host that follows it: the
//! marks and their count, the comparison, and when a change counts as read. The clock is the
//! test's own: it says how much later the next frame is.

mod common;

#[path = "block_changes/compare.rs"]
mod compare;
#[path = "block_changes/live.rs"]
mod live;
#[path = "block_changes/marks.rs"]
mod marks;
#[path = "block_changes/read.rs"]
mod read;
#[path = "block_changes/tasks.rs"]
mod tasks;
#[path = "block_changes/threads.rs"]
mod threads;

use common::*;
use folio_core::{
    Block, BlockChange, ChangeKind, Content, Decision, DecisionOption, Document, Passage, Policy, Reason, Section,
};
use folio_ui::MemoryHost;

/// What the agent did to `was`: every block that differs, on version `version`.
fn changes(was: &Document, now: &Document, version: &str) -> Vec<BlockChange> {
    let mut out = Vec::new();
    let mut add = |block: &str, kind, before, now, after| {
        out.push(BlockChange {
            block: block.to_owned(),
            kind,
            version: version.to_owned(),
            before,
            now,
            after,
            reasons: Vec::new(),
        });
    };
    let gone = |after: Option<&str>| {
        let from = after.map_or(0, |a| was.blocks.iter().position(|b| b.id == a).map_or(0, |i| i + 1));
        let all = was.blocks[from..].iter();
        all.take_while(|b| now.block(&b.id).is_none()).collect::<Vec<_>>()
    };
    for b in gone(None) {
        add(&b.id, ChangeKind::Removed, Some(Passage::of(b)), None, None);
    }
    for b in &now.blocks {
        let new = Passage::of(b);
        match was.block(&b.id).map(Passage::of) {
            None => add(&b.id, ChangeKind::Added, None, Some(new), None),
            Some(old) if !old.reads_as(&new) => add(&b.id, ChangeKind::Changed, Some(old), Some(new), None),
            Some(_) => {}
        }
        if was.block(&b.id).is_some() {
            for g in gone(Some(&b.id)) {
                add(
                    &g.id,
                    ChangeKind::Removed,
                    Some(Passage::of(g)),
                    None,
                    Some(b.id.clone()),
                );
            }
        }
    }
    out
}

fn doc(blocks: Vec<Block>) -> Document {
    Document {
        blocks,
        ..Document::default()
    }
}

fn titled(id: &str, section: Option<Section>, heading: &str, text: &str) -> Block {
    Block {
        section,
        heading: (!heading.is_empty()).then(|| heading.to_owned()),
        ..text_block(id, text)
    }
}

/// A decision the agent made itself.
fn decision(id: &str, question: &str, options: &[(&str, &str)], reason: &str) -> Block {
    let options = options.iter().map(|(label, text)| DecisionOption {
        id: None,
        label: (*label).into(),
        text: (*text).into(),
    });
    let base = folio_ui::sample::document();
    let some = base.blocks.iter().find_map(|b| b.content.decision()).unwrap().clone();
    Block {
        content: Content::Decision(Decision {
            question: question.into(),
            options: options.collect(),
            recommended: Some(0),
            chosen: Some(0),
            own: None,
            decided_by: folio_core::Author::Agent,
            confirmed_at: None,
            waits: None,
            reason: reason.into(),
            ..some
        }),
        ..text_block(id, "")
    }
}

/// The window opened on `now`, after the agent changed `was`; it is the active one.
/// Wide enough for the outline beside the text.
const ROOMY: (f32, f32) = (1200.0, SIZE.1);

fn opened(was: &Document, now: &Document) -> Win {
    opened_with(changes(was, now, "v1"), now, ROOMY)
}

fn opened_with(changes: Vec<BlockChange>, now: &Document, size: (f32, f32)) -> Win {
    let host = MemoryHost::new(now.clone(), Policy::standalone())
        .with_navigation()
        .with_decision_parts();
    host.set_changes(now.clone(), changes);
    let mut w = open(host, None, size);
    w.rt.window_focus(true);
    frame(&mut w, 0.1);
    frame(&mut w, 0.2);
    w
}

fn with_reasons(mut changes: Vec<BlockChange>, reasons: Vec<Reason>) -> Vec<BlockChange> {
    changes[0].reasons = reasons;
    changes
}

/// The next frame, `dt` seconds later.
fn frame(w: &mut Win, dt: f64) {
    w.rt.frame(dt);
}

/// `seconds` go by, with a frame every tenth of one.
fn pass(w: &mut Win, seconds: f64) {
    for _ in 0..(seconds * 10.0).round() as usize {
        frame(w, 0.1);
    }
}

/// A press that takes no time.
fn tap(w: &mut Win, key: &str) {
    let (x, y) = w.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
    w.rt.pointer_down(x, y);
    w.rt.pointer_up(x, y);
    frame(w, 0.02);
}

/// Presses the top of the left edge of an element, beside its words.
fn tap_edge(w: &mut Win, key: &str) {
    let [x, y, ..] = w.rect(key);
    w.rt.pointer_down(x + 5.0, y + 5.0);
    w.rt.pointer_up(x + 5.0, y + 5.0);
    frame(w, 0.02);
}

/// The blocks the host still has as not read.
fn unread(w: &Win) -> Vec<String> {
    use folio_ui::Host;
    let all = w.host.changes().unwrap().unwrap();
    all.into_iter().map(|c| c.block).collect()
}

/// The text drawn in the element keyed `key`: a mark on it is no second text.
fn said(w: &Win, key: &str) -> String {
    let els = w.rt.elements();
    let at = els.iter().find(|e| e.key.as_deref() == Some(key));
    let path = &at.unwrap_or_else(|| panic!("no element `{key}`")).path;
    let mine = els
        .iter()
        .filter(|e| e.role != "mark" && e.path.starts_with(path.as_str()));
    mine.filter_map(|e| e.text.clone()).collect::<Vec<_>>().join(" ")
}

fn label(w: &Win, key: &str) -> String {
    let els = w.rt.elements();
    let e = els.iter().find(|e| e.key.as_deref() == Some(key));
    e.unwrap_or_else(|| panic!("no element `{key}`"))
        .label
        .clone()
        .unwrap_or_default()
}

const LINE: &str = "These words take some room on the page and say little.\n\n";
