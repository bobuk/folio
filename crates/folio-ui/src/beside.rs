//! Threads beside their words (SPEC §7, [`crate::Host::threads_beside`]). In a wide page every
//! open thread is a card on the right, at the first line of its quote, or under the card before
//! it; in a narrow one it stands after the paragraph of its quote. A thread on a whole block, and
//! one whose words cannot be told, stand at the block after the quotes in it. The pointer on a
//! card shows its words and the pointer on the words shows their cards. Closed threads are a
//! count at the block; a press opens them.
//!
//! The window keeps its own copy of the document with every thread where its words are now
//! ([`folio_core::Document::settle_anchors`]), in the order of the page.

use std::cell::Cell;
use std::collections::BTreeSet;

use folio_core::{Anchor, Block, Content, Document, Found, PartKind, Thread, ThreadId};
use rune::{Cx, El, HighlightLayoutQuery, Tx, col, el, row};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::edit::Writes;
use crate::look::Look;
use crate::picked::Drawn;
use crate::reattach::Moving;
use crate::win::Window;
use crate::{instructions, panels, threads};

/// Between two cards.
const GAP: f32 = 8.0;
/// A card not measured yet.
const FIRST: f32 = 96.0;

#[derive(Default)]
pub(crate) struct Beside {
    /// The host wants it ([`crate::Host::threads_beside`]).
    pub on: bool,
    /// The width of the cards on the right of the text; `None`: they stand between the
    /// paragraphs. The view says so before it draws.
    lane: Cell<Option<f32>>,
    /// The card under the pointer, and the threads whose words are under it.
    card: Option<ThreadId>,
    words: BTreeSet<ThreadId>,
    /// The key of the drawn words the pointer is in, with a question or not.
    over: Option<String>,
    /// The threads that quote the diagram or the image under the pointer.
    picture: BTreeSet<ThreadId>,
    /// Counts the moves of the pointer over words: an answer about an older one is late.
    moves: u64,
    /// The thread the person anchors again.
    pub moving: Option<Moving>,
}

impl Beside {
    pub fn new(on: bool) -> Beside {
        Beside {
            on,
            ..Beside::default()
        }
    }

    /// The cards stand between the paragraphs.
    pub fn between(&self) -> bool {
        self.on && self.lane.get().is_none()
    }

    /// The pointer is on the card of `t` or on its words.
    pub fn lit(&self, t: &ThreadId) -> bool {
        self.card.as_ref() == Some(t) || self.words.contains(t)
    }

    /// After a new document: what went from the page is not under the pointer.
    pub fn reload(&mut self, d: &Document) {
        let open = |t: &ThreadId| d.thread(t).is_some_and(|t| !t.closed());
        self.card.take_if(|t| !open(t));
        self.words.retain(open);
        self.picture.retain(open);
        self.moving.take_if(|m| !m.stands(d));
    }
}

/// The part of a decision the anchor's words are drawn in; an anchor with no part is on the
/// words of the answer.
pub(crate) fn drawn_at(b: &Block, a: &Anchor) -> Option<Drawn> {
    let d = b.content.decision()?;
    let (kind, option) = match &a.part {
        Some(p) if p.kind.of_option() => {
            let at = d.options.iter().position(|o| o.id.is_some() && o.id == p.option);
            (p.kind, Some(at?))
        }
        Some(p) => (p.kind, None),
        None if d.own.is_some() => (PartKind::Own, None),
        None => (PartKind::OptionText, Some(d.chosen?)),
    };
    Some(Drawn {
        block: b.id.clone(),
        kind,
        option,
    })
}

/// Puts the threads where their words are now and in the order of the page: by block, in it by
/// quote, and after them the ones at the block itself.
pub(crate) fn arrange(d: &mut Document) {
    if !d.done() {
        d.settle_anchors();
    }
    let place = |d: &Document, t: &Thread| {
        let block = d.blocks.iter().position(|b| b.id == t.block()).unwrap_or(usize::MAX);
        let Found::At(at) = d.find(&t.anchor) else {
            return (block, usize::MAX, 0);
        };
        let part = d.block(&at.block).and_then(|b| drawn_at(b, &t.anchor));
        let part = part.map_or(0, |p| match (p.kind, p.option) {
            (PartKind::OptionLabel, Some(i)) => 1 + 2 * i,
            (PartKind::OptionText, Some(i)) => 2 + 2 * i,
            (PartKind::Own, _) => usize::MAX - 2,
            (PartKind::Reason, _) => usize::MAX - 1,
            _ => 0,
        });
        (block, part, at.start)
    };
    let mut all: Vec<_> = std::mem::take(&mut d.threads);
    let keys: Vec<_> = all.iter().map(|t| place(d, t)).collect();
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|&i| keys[i]);
    let mut slots: Vec<Option<Thread>> = all.drain(..).map(Some).collect();
    d.threads = order.into_iter().filter_map(|i| slots[i].take()).collect();
}

/// The open threads whose words are drawn in the text of `b`, or in the part `at` of it, with
/// their characters there.
pub(crate) fn quotes<'a>(s: &'a Window, b: &Block, at: Option<&Drawn>) -> Vec<(&'a Thread, std::ops::Range<usize>)> {
    let d = &s.snap.document;
    let mine = d.threads.iter().filter(|t| t.block() == b.id && !t.closed());
    mine.filter_map(|t| match d.find(&t.anchor) {
        Found::At(p) if p.block == b.id && (at.is_none() || drawn_at(b, &t.anchor).as_ref() == at) => {
            Some((t, p.start..p.end))
        }
        _ => None,
    })
    .collect()
}

/// The key of a quote on the page.
pub(crate) fn quote_key(t: &ThreadId) -> String {
    format!("quote-{t}")
}

/// The words `e`, drawn under `key`, show the cards of these threads while the pointer is on them.
pub(crate) fn follow(s: &Window, e: El, key: &str, ids: Vec<ThreadId>) -> El {
    if !s.beside.on || ids.is_empty() {
        return e;
    }
    let (moves, key) = (key.to_owned(), key.to_owned());
    e.on_pointer_move_local(move |s: &mut Window, p, tx: &mut Tx| {
        tx.live_only();
        s.beside.moves += 1;
        let (now, ids, key, at) = (s.beside.moves, ids.clone(), moves.clone(), [p.window_x, p.window_y]);
        let query = HighlightLayoutQuery::new("page", ids.iter().map(quote_key));
        tx.read_highlights_after_layout_with(query, move |s: &mut Window, all, tx| {
            let on = |[x, y, w, h]: [f32; 4]| (x..=x + w).contains(&at[0]) && (y..=y + h).contains(&at[1]);
            let hit = |i: usize| {
                let found = all.highlights.get(i).and_then(Option::as_ref);
                found.is_some_and(|h| all.window_lines(h).into_iter().any(on))
            };
            let hits = ids.into_iter().enumerate().filter(|(i, _)| hit(*i));
            let words = hits.map(|(_, t)| t).chain(s.beside.picture.iter().cloned());
            let words: BTreeSet<ThreadId> = words.collect();
            // The pointer may have moved on, or left the words, since then.
            let late = s.beside.moves != now || s.beside.over.as_ref() != Some(&key);
            if late || s.beside.words == words {
                return tx.live_only();
            }
            s.beside.words = words;
        });
    })
    .on_hover_change(move |s: &mut Window, over, tx: &mut Tx| {
        if over {
            s.beside.over = Some(key.clone());
        } else if s.beside.over.take_if(|k| *k == key).is_some() && !s.beside.words.is_empty() {
            return s.beside.words.clear();
        }
        tx.live_only();
    })
}

/// `e` is a diagram or an image these threads quote: it has no words, so the whole of it shows
/// their cards.
pub(crate) fn follow_picture(e: El, ids: Vec<ThreadId>) -> El {
    if ids.is_empty() {
        return e;
    }
    e.on_hover_change(move |s: &mut Window, over, _: &mut Tx| {
        s.beside.words.retain(|t| !ids.contains(t));
        s.beside.picture.clear();
        if over {
            s.beside.picture.extend(ids.iter().cloned());
            s.beside.words.extend(ids.iter().cloned());
        }
    })
}

/// The card of an open thread: the pointer on it shows its words.
fn card(s: &Window, t: &Thread, look: Look) -> El {
    let id = t.id.clone();
    let c = col().key(format!("card-{}", t.id)).w_full();
    let c = c.child(threads::thread(s, t, look));
    c.on_hover_change(move |s: &mut Window, over, tx: &mut Tx| {
        let on = s.beside.card.as_ref() == Some(&id);
        match (over, on) {
            (true, false) => s.beside.card = Some(id.clone()),
            (false, true) => s.beside.card = None,
            _ => tx.live_only(),
        }
    })
}

/// The width of the cards on the right: more for larger text.
fn lane(look: Look) -> f32 {
    (look.page.text.small.size * 24.0).clamp(280.0, 360.0)
}

/// The room for the text and its cards: the window without the outline in the margin and the
/// host's own column (`side`).
fn room(s: &Window, cx: &mut Cx<Window>, side: bool, look: Look) -> (f32, f32) {
    let page = look.page.space.page;
    let side = if side {
        cx.layout_size("side").map_or(0.0, |[w, _]| w + page)
    } else {
        0.0
    };
    let left = if panels::rail_shown(s) {
        panels::width(look).max(page)
    } else {
        page
    };
    (left, cx.window_width() - left - page - side)
}

/// Before the view: whether there is room for the cards on the right of the text. The text keeps
/// a readable width, more for larger letters. With no open thread the text has the middle.
pub(crate) fn track(s: &Window, cx: &mut Cx<Window>, side: bool, look: Look) {
    let any = s.snap.document.threads.iter().any(|t| !t.closed());
    if !s.beside.on || !any {
        return s.beside.lane.set(None);
    }
    let least = look.page.text.body.size * 34.0 + look.page.space.page + lane(look);
    let (_, room) = room(s, cx, side, look);
    s.beside.lane.set((room >= least).then(|| lane(look)));
}

/// Where the text starts: in the middle of the window, or as near to it as the outline on its left
/// and what stands on its right let it.
pub(crate) fn left(s: &Window, cx: &mut Cx<Window>, side: bool, look: Look) -> f32 {
    let (left, room) = room(s, cx, side, look);
    let cards = s.beside.lane.get().map_or(0.0, |lane| look.page.space.page + lane);
    let text = (room - cards).min(look.page.space.column_width);
    let middle = (cx.window_width() - text) / 2.0;
    middle.min(left + room - cards - text).max(left)
}

/// The width of the text in a column `w` points wide.
pub(crate) fn text_width(s: &Window, w: f32, look: Look) -> f32 {
    let space = &look.page.space;
    let cards = s.beside.lane.get().filter(|_| s.beside.on);
    let taken = cards.map_or(0.0, |lane| space.page + lane);
    (w - taken).min(space.column_width)
}

/// The text column with the cards on its right, each at the first line of its quote and under
/// the one before it. The column is as high as they need.
pub(crate) fn column(s: &Window, cx: &mut Cx<Window>, c: El, look: Look) -> El {
    let Some(lane) = s.beside.lane.get() else {
        return c.max_w(look.page.space.column_width);
    };
    let gap = look.page.space.page;
    let c = c.max_w(look.page.space.column_width + gap + lane).pr(gap + lane);
    let [top, width] = cx.layout_with("column", |r| [r[1], r[2]]).unwrap_or_default();
    let d = &s.snap.document;
    let mut end = 0.0;
    let mut cards = Vec::new();
    for t in d.threads.iter().filter(|t| !t.closed()) {
        let y = |key: String| cx.layout_with(&key, |r| r[1]).map(|y| y - top);
        let at = match d.find(&t.anchor) {
            Found::At(_) => y(quote_key(&t.id)),
            _ => None,
        };
        let at = at.or_else(|| y(format!("top-{}", t.block()))).unwrap_or(end).max(end);
        let high = cx.layout_size(&format!("card-{}", t.id)).map_or(FIRST, |[_, h]| h);
        end = at + high + GAP;
        cards.push(card(s, t, look).absolute(width - lane, at).w(lane));
    }
    c.children(cards).min_h((end - GAP).max(0.0))
}

/// What stands at a part of a decision in a narrow page: the cards of the quotes in it.
pub(crate) fn after(s: &Window, b: &Block, kind: PartKind, option: Option<usize>, look: Look) -> Vec<El> {
    if !s.beside.between() {
        return Vec::new();
    }
    let at = Drawn {
        block: b.id.clone(),
        kind,
        option,
    };
    let mine = quotes(s, b, Some(&at)).into_iter();
    mine.map(|(t, _)| card(s, t, look)).collect()
}

/// The words of a block between which the cards stand: the threads and the characters where
/// their quotes end.
pub(crate) fn between<'a>(s: &'a Window, b: &Block) -> Vec<(&'a Thread, usize)> {
    if !s.beside.between() {
        return Vec::new();
    }
    quotes(s, b, None).into_iter().map(|(t, r)| (t, r.end)).collect()
}

pub(crate) fn cards(s: &Window, all: Vec<&Thread>, look: Look) -> Vec<El> {
    all.into_iter().map(|t| card(s, t, look)).collect()
}

/// Under a block: in a narrow page the threads that no paragraph has (on the whole block, with
/// no certain place, or on words an open editor covers), then the count of the closed ones.
pub(crate) fn under(s: &Window, b: &Block, look: Look) -> Vec<El> {
    let mut out = Vec::new();
    if s.beside.between() {
        let covered = match &b.content {
            Content::Text { .. } => s.editor_on(&b.id, Writes::Text).is_some(),
            Content::Decision(_) => !s.decision_parts(),
        };
        let shown: Vec<&ThreadId> = match covered {
            true => Vec::new(),
            false => quotes(s, b, None).into_iter().map(|(t, _)| &t.id).collect(),
        };
        let mine = s
            .snap
            .document
            .threads
            .iter()
            .filter(|t| t.block() == b.id && !t.closed());
        out.extend(mine.filter(|t| !shown.contains(&&t.id)).map(|t| card(s, t, look)));
    }
    out.extend(closed(s, b, look));
    out
}

/// The threads whose block is not in the document any more, at the end of the page.
pub(crate) fn homeless(s: &Window, look: Look) -> Vec<El> {
    let d = &s.snap.document;
    if !s.beside.between() {
        return Vec::new();
    }
    let gone = |t: &&Thread| !t.closed() && d.block(t.block()).is_none();
    d.threads.iter().filter(gone).map(|t| card(s, t, look)).collect()
}

/// How many closed threads a block has, with the instructions that remain in them; a press opens
/// them all, and another hides them. A search or a way to a place opens one.
fn closed(s: &Window, b: &Block, look: Look) -> Option<El> {
    let mine = s.snap.document.threads.iter();
    let mine: Vec<&Thread> = mine.filter(|t| t.block() == b.id && t.closed()).collect();
    if mine.is_empty() {
        return None;
    }
    let open: Vec<&Thread> = mine.iter().copied().filter(|t| s.unfolded.contains(&t.id)).collect();
    let all = open.len() == mine.len();
    let ids: Vec<ThreadId> = mine.iter().map(|t| t.id.clone()).collect();
    let words = look.tf("closed_threads", &[("n", &mine.len().to_string())]);
    let count = Button::new(words)
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .help(look.tr(if all { "closed_hide" } else { "closed_show" }))
        .on_press(move |s: &mut Window| {
            for id in &ids {
                match all {
                    true => s.unfolded.remove(id),
                    false => s.unfolded.insert(id.clone()),
                };
            }
        })
        .build(look.k)
        .key(format!("closed-count-{}", b.id));
    let remain: usize = mine.iter().map(|t| t.open_instructions().count()).sum();
    let remain = (s.instructions() && remain > 0).then(|| {
        instructions::count("folded_open", remain, look)
            .font(look.page.text.note)
            .key(format!("closed-open-{}", b.id))
    });
    let line = row().w_full().gap(look.page.space.apart).items_center();
    let mut c = col()
        .key(format!("closed-{}", b.id))
        .selection_group(true)
        .w_full()
        .gap(look.page.space.block)
        .child(line.child(count).children(remain));
    if !open.is_empty() {
        let open = open.into_iter().map(|t| threads::thread(s, t, look));
        let list = col()
            .key(format!("history-{}", b.id))
            .w_full()
            .gap(look.page.space.block);
        c = c.child(list.children(open));
    }
    Some(c)
}

/// A mark with no size in a card that is lit, as a chosen option has one.
pub(crate) fn lit(s: &Window, t: &ThreadId) -> Option<El> {
    s.beside
        .lit(t)
        .then(|| el().absolute(0.0, 0.0).size(0.0, 0.0).key(format!("lit-{t}")))
}
