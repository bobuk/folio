//! What is new in the window since its last draw (SPEC §7.2): the view tells here, before it draws,
//! what it is about to show, and what differs starts to move. The first draw only looks, and so
//! does the first one after the window was hidden: nothing is played for what nobody saw. Blocks and
//! answers that are finished are found when a new snapshot comes ([`Motions::follow`]).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use folio_core::{Author, Block, Content, Document, MessageId, ThreadId};
use rune::Cx;

use super::{Effect, Motions};
use crate::blocks::WORDS;
use crate::host::Snapshot;
use crate::parts::block_key;
use crate::status;
use crate::win::Window;
use crate::{agent, panels};

/// What one draw shows.
#[derive(Clone, Default)]
struct Draw {
    /// The row with the box of the current answer, by its decision.
    boxes: BTreeMap<String, String>,
    /// The rows with a full circle.
    full: BTreeSet<String>,
    /// The blocks with the mark of what waits.
    waits: BTreeSet<String>,
    /// Threads, messages and the field of a question.
    shown: BTreeSet<String>,
    /// The words of the agent about its work, by where they stand.
    notes: BTreeMap<String, String>,
    writes: BTreeSet<String>,
    outline: bool,
    ready: bool,
    left: usize,
}

#[derive(Default)]
pub(crate) struct Seen {
    last: RefCell<Option<Draw>>,
    /// Where the box of an answer started, from the top of its list: its top and its height.
    from: RefCell<BTreeMap<String, [f32; 2]>>,
    /// Where it is now.
    boxes: RefCell<BTreeMap<String, [f32; 2]>>,
    /// The height a changed block had, once a draw knows it, and the one it has now.
    heights: RefCell<BTreeMap<String, f32>>,
    high: RefCell<BTreeMap<String, f32>>,
    /// The height of the blocks the agent writes anew: the light goes along it.
    blocks: RefCell<BTreeMap<String, f32>>,
    /// What the page holds its place by while heights change.
    hold: RefCell<Option<String>>,
    /// How many things held Done before.
    pub left: Cell<usize>,
}

/// The key of the row that shows the answer of a decision, chosen or about to be.
pub(crate) fn row_of(s: &Window, b: &Block) -> Option<String> {
    let d = b.content.decision()?;
    let option = |i: usize| format!("opt-{}-{i}", b.id);
    match (0..d.options.len()).find(|&i| s.waits_on(&b.id, i)) {
        Some(i) => Some(option(i)),
        None => chosen(b),
    }
}

/// The key of the row of the answer itself.
fn chosen(b: &Block) -> Option<String> {
    let d = b.content.decision()?;
    match d.own {
        Some(_) => Some(format!("own-{}", b.id)),
        None => d.chosen.map(|i| format!("opt-{}-{i}", b.id)),
    }
}

/// The element whose height is that of a block's words.
fn words_key(b: &Block) -> String {
    match &b.content {
        Content::Text { .. } => format!("{WORDS}{}", b.id),
        Content::Decision(_) => format!("decision-{}", b.id),
    }
}

/// The place a block's words stand in.
pub(crate) fn body_key(id: &str) -> String {
    format!("body-{id}")
}

pub(crate) fn thread_key(t: &ThreadId) -> String {
    format!("thread-{t}")
}

pub(crate) fn message_key(m: &MessageId) -> String {
    format!("msg-{m}")
}

pub(crate) fn live_key(t: &ThreadId) -> String {
    format!("live-{t}")
}

impl Draw {
    fn of(s: &Window) -> Draw {
        let snap = &s.snap;
        let d = &snap.document;
        let open = d.threads.iter().filter(|t| !t.closed() || s.unfolded.contains(&t.id));
        let mut shown = BTreeSet::new();
        let mut notes = BTreeMap::new();
        for t in open {
            shown.insert(thread_key(&t.id));
            shown.extend(t.messages.iter().map(|m| message_key(&m.id)));
            if let Some(status::Live::Answering(note)) = status::live(t, &snap.agent, s.opened, s.now) {
                notes.insert(live_key(&t.id), note);
            }
        }
        shown.extend(s.composer.as_ref().map(|c| format!("ask-{}", c.block)));
        notes.extend(agent::note(s).map(|n| ("agent-words".to_owned(), n)));
        Draw {
            boxes: (d.blocks.iter())
                .filter_map(|b| Some((b.id.clone(), row_of(s, b)?)))
                .collect(),
            full: d.blocks.iter().filter_map(chosen).collect(),
            waits: match d.done() {
                true => BTreeSet::new(),
                false => snap.readiness.waiting.iter().cloned().collect(),
            },
            shown,
            notes,
            writes: agent::writes(s),
            outline: panels::rail_shown(s) || s.nav.over.borrow().is_some(),
            ready: snap.readiness.ready() && !d.done(),
            left: s.blockers().len(),
        }
    }
}

fn between(a: [f32; 2], b: [f32; 2], part: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part]
}

/// The place of a row in the list of its decision: its top and its height.
fn row_at(cx: &Cx<Window>, block: &str, row: &str) -> Option<[f32; 2]> {
    let top = cx.layout_with(&format!("options-{block}"), |r| r[1])?;
    cx.layout(row).map(|r| [r[1] - top, r[3]])
}

/// The selected words, or what the person reads: the first part of the page that is on the screen.
fn reading(s: &Window, cx: &Cx<Window>) -> Option<String> {
    if let Some(path) = s.selected_path() {
        return Some(path.to_owned());
    }
    let top = cx.layout_with("page", |r| r[1])? + s.motion.down.get() + 0.5;
    let below = |key: &String| cx.layout(key).is_some_and(|r| r[3] > 0.0 && r[1] + r[3] > top);
    let d = &s.snap.document;
    d.blocks.iter().filter(|b| below(&block_key(&b.id))).find_map(|b| {
        let threads = d.threads.iter().filter(|t| !s.beside.on && t.block() == b.id);
        let said = threads.flat_map(|t| t.messages.iter().map(|m| message_key(&m.id)).chain([thread_key(&t.id)]));
        let mut parts = [format!("top-{}", b.id), body_key(&b.id)].into_iter().chain(said);
        parts.find(below).or_else(|| Some(block_key(&b.id)))
    })
}

/// Before the view: starts what the last draw did not show, and finds where the things on their way
/// are. The page alone has them; the view of the tasks does not call this.
pub(crate) fn see(s: &Window, cx: &Cx<Window>) {
    let m = &s.motion;
    let now = Draw::of(s);
    let was = m.seen.last.replace(Some(now.clone()));
    if let Some(was) = was.filter(|_| !m.unseen.get()) {
        differ(m, cx, &was, &now);
    }
    m.unseen.set(false);
    m.seen.place(s, m, cx, &now);
}

fn differ(m: &Motions, cx: &Cx<Window>, was: &Draw, now: &Draw) {
    for (block, row) in &now.boxes {
        let Some(old) = was.boxes.get(block).filter(|old| *old != row) else {
            continue;
        };
        let at = m.seen.boxes.borrow().get(block).copied();
        if let Some(at) = at.or_else(|| row_at(cx, block, old)) {
            m.seen.from.borrow_mut().insert(block.clone(), at);
            m.start(Effect::Choice, block);
        }
    }
    for row in now.full.difference(&was.full) {
        m.turn(Effect::Circle, row, 1.0);
    }
    for row in was.full.difference(&now.full) {
        m.turn(Effect::Circle, row, 0.0);
    }
    for block in was.waits.difference(&now.waits) {
        m.start(Effect::Dot, block);
    }
    for key in now.shown.difference(&was.shown) {
        m.start(Effect::Reveal, key);
    }
    for (key, note) in &now.notes {
        if was.notes.get(key).is_some_and(|old| old != note) {
            m.start(Effect::Note, key);
        }
    }
    for block in now.writes.difference(&was.writes) {
        m.turn(Effect::Dim, block, 1.0);
    }
    for block in was.writes.difference(&now.writes) {
        // New words come at once as bright as they are; the old ones that stay grow bright again.
        match m.at(Effect::Flash, block) {
            Some(_) => m.stop_at(Effect::Dim, block),
            None => m.turn(Effect::Dim, block, 0.0),
        }
    }
    if now.outline && !was.outline {
        m.start(Effect::Outline, "");
    }
    match (was.ready, now.ready) {
        (false, true) => m.start(Effect::Fill, ""),
        (true, false) => m.stop_at(Effect::Fill, ""),
        _ => {}
    }
    if was.left != now.left && was.left > 0 && now.left > 0 {
        m.seen.left.set(was.left);
        m.start(Effect::Count, "");
    }
}

impl Seen {
    /// Finds where the boxes of the answers and the changed blocks are in this draw.
    fn place(&self, s: &Window, m: &Motions, cx: &Cx<Window>, now: &Draw) {
        let (from, mut boxes) = (self.from.borrow(), self.boxes.borrow_mut());
        boxes.clear();
        for (block, from) in &*from {
            let Some(part) = m.at(Effect::Choice, block) else {
                continue;
            };
            if let Some(to) = now.boxes.get(block).and_then(|row| row_at(cx, block, row)) {
                boxes.insert(block.clone(), between(*from, to, part));
            }
        }
        let tall = |id: &String| Some((id.clone(), cx.layout_size(&block_key(id))?[1]));
        *self.blocks.borrow_mut() = now.writes.iter().filter_map(tall).collect();
        let (mut heights, mut high) = (self.heights.borrow_mut(), self.high.borrow_mut());
        high.clear();
        for b in &s.snap.document.blocks {
            let grows = m.at(Effect::Height, &b.id);
            let Some(part) = grows.or_else(|| m.at(Effect::Accept, &words_key(b))) else {
                heights.remove(&b.id);
                continue;
            };
            let height = |key: &str| cx.layout_size(key).map(|[_, h]| h);
            let Some(whole) = height(&words_key(b)) else { continue };
            let from = *heights
                .entry(b.id.clone())
                .or_insert_with(|| height(&body_key(&b.id)).unwrap_or(whole));
            high.insert(b.id.clone(), from + (whole - from) * part);
        }
        *self.hold.borrow_mut() = match high.is_empty() {
            true => None,
            false => reading(s, cx),
        };
    }

    /// The first part of the page on the screen, or the selected words, as the last draw laid them
    /// out: these stay where they are.
    pub fn reading(&self) -> Option<String> {
        self.hold.borrow().clone()
    }

    /// The box of the answer on its way in this decision: its top in the list and its height.
    pub fn sliding(&self, block: &str) -> Option<[f32; 2]> {
        self.boxes.borrow().get(block).copied()
    }

    /// The height of a block the agent writes anew, as the last draw laid it out.
    pub fn block(&self, id: &str) -> f32 {
        self.blocks.borrow().get(id).copied().unwrap_or(0.0)
    }

    /// The height of a block's words, while it changes.
    pub fn height(&self, block: &str) -> Option<f32> {
        self.high.borrow().get(block).copied()
    }
}

/// The words of a block the agent may write anew; the choice of an option is not among them.
fn written(b: &Block) -> String {
    match &b.content {
        Content::Text { text } => text.clone(),
        Content::Decision(d) => {
            let options = d.options.iter().flat_map(|o| [o.label.as_str(), o.text.as_str()]);
            let all = [d.question.as_str(), d.reason.as_str()].into_iter().chain(options);
            all.collect::<Vec<_>>().join("\n")
        }
    }
}

impl Motions {
    /// A new snapshot came that is no work of the person here: the blocks and the answers that are
    /// finished in it come in.
    pub fn follow(&self, old: &Snapshot, new: &Snapshot) {
        if old.failed() || new.failed() {
            return;
        }
        let was: &Document = &old.document;
        for b in &new.document.blocks {
            let text = matches!(b.content, Content::Text { .. });
            match was.block(&b.id) {
                Some(o) if written(o) == written(b) => continue,
                Some(_) => {
                    self.seen.heights.borrow_mut().remove(&b.id);
                    self.start(Effect::Height, &b.id);
                    self.start(Effect::Flash, &b.id);
                }
                None => {}
            }
            if text {
                self.wave(words_key(b));
            }
        }
        for t in &new.document.threads {
            let had = |m: &MessageId| was.thread(&t.id).is_some_and(|t| t.messages.iter().any(|o| o.id == *m));
            for m in t.messages.iter().filter(|m| m.author == Author::Agent && !had(&m.id)) {
                self.wave(message_key(&m.id));
            }
        }
    }

    /// How full the circle of a row is.
    pub fn fullness(&self, row: &str, on: bool) -> f32 {
        self.at(Effect::Circle, row).unwrap_or(if on { 1.0 } else { 0.0 })
    }

    /// How pale the old words of a block are.
    pub fn paleness(&self, block: &str, writes: bool) -> f32 {
        self.at(Effect::Dim, block).unwrap_or(if writes { 1.0 } else { 0.0 })
    }
}
