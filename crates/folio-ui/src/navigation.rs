//! Ways through a long document (SPEC §7): its places ([`crate::places`]), from one thing that holds
//! Done to the next ([`crate::blockers`]), and the panels that lead to them. A host
//! turns each part on ([`crate::Host::outline`], [`crate::Host::search`],
//! [`crate::Host::attention`]). When the place the person came to goes, they go on from the next one
//! that is still there. Nothing here writes to the document.

use std::cell::{Cell, RefCell};

use folio_core::{ChangeKind, Document};
use rune::{Curve, El, ElementInfo, Key, KeyEvent, LiveRegion, ScrollAlign, ScrollGlide, ScrollPos, ScrollSource, Tx};

use crate::changes::Gone;
use crate::host::Host;
use crate::look::Look;
use crate::motion::{Effect, JOURNEY, Motion, TRAVEL, see};
use crate::parts::block_key;
use crate::places::{Target, block_of, entry_words, groups, index, place_key, section_key, thread_of};
use crate::search::Search;
use crate::texts;
use crate::win::Window;

/// From this width on the outline stands in the margin of the text; below it opens over the text.
pub(crate) const WIDE: f32 = 1140.0;

/// The room above a place the page scrolled to.
pub(crate) const ABOVE: f32 = 12.0;

/// What the host turned on, asked once.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Can {
    pub outline: bool,
    pub search: bool,
    pub attention: bool,
}

impl Can {
    pub fn of(host: &dyn Host) -> Can {
        Can {
            outline: host.outline(),
            search: host.search(),
            attention: host.attention(),
        }
    }

    pub fn any(self) -> bool {
        self.outline || self.search || self.attention
    }
}

/// What had the focus before a panel opened: its key, or nothing.
#[derive(Clone, Debug)]
pub(crate) struct Back(Option<String>);

impl Back {
    pub fn of(tx: &Tx) -> Back {
        // Of an element with no key: the nearest one around it that has one.
        let around = || tx.focused_path()?.rsplit('/').find(|k| !k.starts_with('#'));
        Back(tx.focused().or_else(around).map(str::to_owned))
    }

    pub fn restore(self, tx: &mut Tx) {
        match self.0 {
            Some(key) => tx.focus(key, true),
            None => tx.blur(),
        }
    }
}

/// Words instead of a place to go to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Notice {
    /// Nothing holds Done.
    Nothing,
    /// Done waits for the first block.
    Empty,
    /// The place is not in the document any more.
    Gone,
}

/// The place the person came to last.
#[derive(Clone, Debug)]
pub(crate) struct At {
    target: Target,
    /// The place itself went; this is the next one after it, not visited yet.
    next: bool,
}

#[derive(Default)]
pub(crate) struct Nav {
    pub can: Can,
    /// The margin has room for the outline; the view says so.
    pub wide: Cell<bool>,
    /// The outline in the margin, and the one over the text: open, with what had the focus before.
    /// Both are closed when the window opens, and the view closes one for good when the window gets
    /// the width of the other: only the person opens an outline.
    pub rail: RefCell<Option<Back>>,
    pub over: RefCell<Option<Back>>,
    /// The list of what holds Done: open, with what had the focus before.
    pub remaining: Option<Back>,
    /// The help: open, with what had the focus before.
    pub help: Option<Back>,
    pub search: Search,
    pub notice: Option<Notice>,
    pub at: Option<At>,
    /// The person scrolled after they came to `at`.
    pub scrolled: bool,
    /// The page is at its end.
    pub end: bool,
    /// The outline's current row as drawn, and the last one scrolled into its list.
    pub current: RefCell<Option<Target>>,
    pub revealed: Option<Target>,
}

/// A row of the outline.
pub(crate) struct Entry {
    pub target: Target,
    pub words: String,
    /// Under a section's title.
    pub inside: bool,
    pub waits: bool,
    /// An answer the person has not looked at, or a block the document says is new.
    pub new: bool,
    /// What the agent did to it, not read yet.
    pub change: Option<ChangeKind>,
}

/// A place the window takes the person to: it can have the focus, but neither Tab nor a click
/// gives it.
pub(crate) fn place(s: &Window, e: El, look: Look) -> El {
    if !s.nav.can.any() && !s.changes.on {
        return e;
    }
    e.focusable(true)
        .tab_index(-1)
        .keyboard_focus_only()
        .focus_ring(2.0, 2.0, look.accent)
}

impl Window {
    pub(crate) fn entries(&self) -> Vec<Entry> {
        let d = &self.snap.document;
        let gone = |g: &Gone, inside: bool| Entry {
            target: Target::Gone(g.block.clone()),
            words: self.gone_words(g),
            inside,
            waits: false,
            new: false,
            change: self.changes.kind(&g.block),
        };
        let mut out: Vec<Entry> = self.gone_alone().into_iter().map(|g| gone(g, false)).collect();
        for (sec, r) in groups(&d.blocks) {
            if let Some(sec) = sec {
                out.push(Entry {
                    target: Target::Section(sec, d.blocks[r.start].id.clone()),
                    words: texts::t(self.lang(), crate::view::section_words(sec)).to_owned(),
                    inside: false,
                    waits: false,
                    new: false,
                    change: None,
                });
            }
            for b in &d.blocks[r] {
                out.extend(self.gone_at(&b.id, true).into_iter().map(|g| gone(g, sec.is_some())));
                let mut mine = d.threads.iter().filter(|t| t.block() == b.id);
                out.push(Entry {
                    target: Target::Block(b.id.clone()),
                    words: entry_words(b, self.decision_parts()),
                    inside: sec.is_some(),
                    waits: self.snap.readiness.waiting.contains(&b.id),
                    new: (!self.changes.on && !b.seen) || mine.any(|t| self.fresh(t)),
                    change: self.changes.kind(&b.id),
                });
                out.extend(self.gone_at(&b.id, false).into_iter().map(|g| gone(g, sec.is_some())));
            }
        }
        out
    }

    /// The place the person came to and still is at: they have not scrolled since.
    pub(crate) fn came_to(&self) -> Option<&Target> {
        let at = self.nav.at.as_ref()?;
        (!at.next && !self.nav.scrolled).then_some(&at.target)
    }

    /// Goes to the next thing that holds Done: after the place the person came to last, or, when
    /// they scrolled away from it, from what the page shows. It goes round, and writes nothing.
    pub(crate) fn next_attention(&mut self, tx: &mut Tx) {
        tx.read_elements(|s: &mut Window, all, tx| s.next_from(all, tx));
    }

    fn next_from(&mut self, elements: &[ElementInfo], tx: &mut Tx) {
        let wants = self.blockers();
        if wants.is_empty() {
            let empty = self.snap.readiness.empty && !self.snap.document.done();
            return self.say(if empty { Notice::Empty } else { Notice::Nothing }, tx);
        }
        let d = &self.snap.document;
        let rect = |k: &str| elements.iter().find(|e| e.key.as_deref() == Some(k)).map(|e| e.rect);
        let page = rect("page").unwrap_or_default();
        // The top and bottom of a place on the page; a folded thread stands for what is
        // in it, and the count of a block's closed threads for each of them.
        let edges = |t: &Target| {
            let folded = || rect(&place_key(d, &Target::Thread(thread_of(d, t)?)));
            let counted = || rect(&format!("closed-{}", d.thread(&thread_of(d, t)?)?.block()));
            let r = rect(&place_key(d, t)).or_else(folded).or_else(counted);
            r.map(|r| (r[1], r[1] + r[3]))
        };
        let top = page[1] + ABOVE;
        let below = |t: &Target| edges(t).is_some_and(|(_, bottom)| bottom > top);
        let shows = |t: &Target| below(t) && edges(t).is_some_and(|(y, _)| y < page[1] + page[3]);
        let all = self.order();
        let place = |t: &Target| index(d, &all, t);
        let kept = self.nav.at.as_ref().filter(|a| !self.nav.scrolled || shows(&a.target));
        let next = match kept.and_then(|a| Some((place(&a.target)?, a.next))) {
            Some((at, true)) => wants.iter().position(|t| place(t) >= Some(at)),
            Some((at, false)) => wants.iter().position(|t| place(t) > Some(at)),
            None => wants.iter().position(below),
        };
        let target = wants[next.unwrap_or(0)].clone();
        self.go(target, tx);
    }

    /// Takes the page and the focus to a place; panels over the text close.
    pub(crate) fn go(&mut self, target: Target, tx: &mut Tx) {
        self.go_showing(target, None, tx);
    }

    /// [`Window::go`], with the line the page starts at when it is not the place's own first one.
    pub(crate) fn go_showing(&mut self, target: Target, line: Option<String>, tx: &mut Tx) {
        let d = &self.snap.document;
        let mut all = self.order();
        let Some(at) = index(d, &all, &target) else {
            return self.say(Notice::Gone, tx);
        };
        let target = all.swap_remove(at);
        let focus = place_key(d, &target);
        // A decision is shown from its heading.
        let show = match &target {
            Target::Decision(b) => block_key(b),
            _ => focus.clone(),
        };
        let lit = match thread_of(d, &target) {
            Some(t) => see::thread_key(&t),
            None => block_of(d, &target).map_or_else(|| show.clone(), |b| block_key(&b)),
        };
        self.uncover();
        self.arrive(Some(target));
        tx.focus(focus, true);
        let to = line.unwrap_or(show);
        self.motion.stop(Effect::Arrive);
        self.motion.start(Effect::Arrive, lit);
        match self.motion.mode() {
            // Rune's own glide: it follows its place, and the wheel takes the page from it.
            Motion::Lively => tx.scroll_key_glide(
                to,
                ScrollAlign::Start(ABOVE),
                ScrollGlide::new().curve(Curve::tween(JOURNEY, TRAVEL)),
            ),
            _ => tx.scroll_key_to(to, ABOVE),
        }
    }

    /// A closed thread at `target` unfolds, and stays closed.
    pub(crate) fn unfold(&mut self, target: &Target) {
        let d = &self.snap.document;
        let thread = thread_of(d, target);
        self.unfolded
            .extend(thread.filter(|t| d.thread(t).is_some_and(|t| t.closed())));
    }

    /// The person is at `target` now; a closed thread there unfolds.
    pub(crate) fn arrive(&mut self, target: Option<Target>) {
        if let Some(target) = &target {
            self.unfold(target);
        }
        self.nav.notice = None;
        self.nav.scrolled = false;
        self.nav.at = target.map(|target| At { target, next: false });
    }

    /// Closes the panels over the text; gives what had the focus before the first of them.
    fn uncover(&mut self) -> Option<Back> {
        let help = self.nav.help.take();
        self.nav.over.get_mut().take().or(help)
    }

    pub(crate) fn say(&mut self, what: Notice, tx: &mut Tx) {
        if let Some(back) = self.uncover() {
            back.restore(tx);
        }
        self.nav.notice = Some(what);
        tx.announce(texts::t(self.lang(), what.words()), LiveRegion::Polite);
    }

    /// The search button: the search takes the way back from the panels it closes.
    pub(crate) fn press_search(&mut self, tx: &mut Tx) {
        let back = self.uncover().unwrap_or_else(|| Back::of(tx));
        self.open_search(back, tx);
    }

    /// Shows or hides the outline: in the margin of a wide window, over the text of a narrow one.
    pub(crate) fn toggle_outline(&mut self, tx: &mut Tx) {
        let wide = self.nav.wide.get();
        let shown = match wide {
            true => self.nav.rail.get_mut().is_some(),
            false => self.nav.over.get_mut().is_some(),
        };
        let back = self.uncover();
        if shown {
            self.hide_rail(tx);
            return back.into_iter().for_each(|b| b.restore(tx));
        }
        let back = Some(back.unwrap_or_else(|| Back::of(tx)));
        match wide {
            true => *self.nav.rail.get_mut() = back,
            false => *self.nav.over.get_mut() = back,
        }
        self.nav.revealed = None;
        let entries = self.entries();
        let current = self.nav.current.borrow().clone();
        if let Some(target) = current.or_else(|| entries.first().map(|e| e.target.clone())) {
            tx.focus_when_shown(self.row_key(&target), true);
        }
    }

    fn hide_rail(&mut self, tx: &mut Tx) {
        // The focus stays where it is, unless it was in the outline.
        if let Some(back) = self.nav.rail.take()
            && tx.focus_within("outline")
        {
            back.restore(tx);
        }
    }

    /// The key of a place's row in the outline.
    pub(crate) fn row_key(&self, t: &Target) -> String {
        match t {
            Target::Section(sec, b) => format!("outline-{}", section_key(&self.snap.document, *sec, b)),
            other => format!("outline-{}", place_key(&self.snap.document, other)),
        }
    }

    fn toggle_help(&mut self, tx: &mut Tx) {
        match self.nav.help.take() {
            Some(back) => back.restore(tx),
            None => self.open_help(tx),
        }
    }

    pub(crate) fn open_help(&mut self, tx: &mut Tx) {
        self.nav.help = Some(Back::of(tx));
        tx.focus_when_shown("help-close", true);
    }

    /// Closes the top panel and gives the focus back.
    pub(crate) fn close_panel(&mut self, tx: &mut Tx) -> bool {
        self.changes.sight.act(tx);
        if let Some(back) = self.nav.help.take().or_else(|| self.nav.over.get_mut().take()) {
            back.restore(tx);
        } else if self.close_remaining(tx) {
        } else if self.nav.search.open.is_some() {
            self.close_search(tx);
        } else {
            return self.nav.notice.take().is_some();
        }
        true
    }

    /// Escape in a panel: the host's parts first, as for every key, then a question at a selection,
    /// which floats over the panel.
    pub(crate) fn escape(&mut self, tx: &mut Tx) {
        let esc = KeyEvent {
            key: Key::Escape,
            mods: Default::default(),
        };
        if !self.parts().on_key(self, &esc, tx) && !crate::composer::on_key(self, &esc, tx) {
            self.close_panel(tx);
        }
    }

    /// Escape in the outline in the margin hides it, when no panel is over it.
    pub(crate) fn escape_rail(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let nav = &self.nav;
        let panel = nav.help.is_some() || nav.remaining.is_some() || nav.search.open.is_some() || nav.notice.is_some();
        if ev.key != Key::Escape || panel {
            return false;
        }
        if !self.parts().on_key(self, ev, tx) {
            self.hide_rail(tx);
        }
        true
    }

    /// The keys of the panels, after the host's own.
    pub(crate) fn nav_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let can = self.nav.can;
        let shift = ev.mods.shift;
        if can.outline && shift && ev.is_command('o') {
            self.toggle_outline(tx);
        } else if can.search && !shift && ev.is_command('f') {
            // The search opens under the other panels: they close, and it takes their way back.
            self.press_search(tx);
        } else if can.attention && shift && ev.is_command('j') {
            self.next_attention(tx);
        } else if can.any() && (ev.is_command('/') || ev.is_command('?')) {
            self.toggle_help(tx);
        } else {
            return ev.key == Key::Escape && self.close_panel(tx);
        }
        true
    }

    /// The page scrolled: by the person's hand it leaves the place they came to.
    pub(crate) fn scrolled(&mut self, pos: ScrollPos, tx: &mut Tx) {
        let end = pos.max[1] > 0.5 && pos.offset[1] >= pos.max[1] - 1.0;
        let by_hand = !matches!(pos.source, ScrollSource::None | ScrollSource::Programmatic);
        self.changes.sight.moved(by_hand, tx);
        let lit = by_hand && self.motion.stop(Effect::Arrive);
        if !lit && end == self.nav.end && (!by_hand || self.nav.scrolled) {
            return tx.live_only();
        }
        self.nav.end = end;
        self.nav.scrolled |= by_hand;
    }

    /// A new snapshot came in place of `old`, whose places were `was`: a place that went gives way to the next one after it
    /// that is still there.
    pub(crate) fn reload_nav(&mut self, old: &Document, was: &[Target], old_lang: texts::Lang) {
        if !self.nav.can.any() && !self.changes.on {
            return;
        }
        let d = &self.snap.document;
        let now = self.order();
        if let Some(at) = self.nav.at.take() {
            self.nav.at = if let Some(i) = index(d, &now, &at.target) {
                let target = now[i].clone();
                Some(At { target, ..at })
            } else {
                let from = index(old, was, &at.target).map_or(was.len(), |i| i + 1);
                let next = was[from..].iter().find(|t| index(d, &now, t).is_some());
                next.map(|t| At {
                    target: t.clone(),
                    next: true,
                })
            };
        }
        let over = match self.nav.notice {
            Some(Notice::Nothing) => !self.snap.readiness.ready(),
            Some(Notice::Empty) => !self.snap.readiness.empty,
            _ => false,
        };
        if over {
            self.nav.notice = None;
        }
        self.reload_search(old, old_lang);
    }
}

impl Notice {
    /// The key of its words.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Notice::Nothing => "nothing_waits",
            Notice::Empty => "empty_document",
            Notice::Gone => "place_gone",
        }
    }
}
