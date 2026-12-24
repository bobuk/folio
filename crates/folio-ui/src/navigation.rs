//! Ways through a long document (SPEC §7): what waits for the person in its places
//! ([`crate::places`]), what holds Done, and the panels that lead to them. A host
//! turns each part on ([`crate::Host::outline`], [`crate::Host::search`],
//! [`crate::Host::attention`]). When the place the person came to goes, they go on from the next one
//! that is still there. Nothing here writes to the document.

use std::cell::{Cell, RefCell};

use folio_core::{ChangeKind, Document, Readiness, SuggestionStatus};
use rune::{El, ElementInfo, Key, KeyEvent, LiveRegion, ScrollPos, ScrollSource, Tx};

use crate::changes::Gone;
use crate::host::Host;
use crate::look::Look;
use crate::parts::block_key;
use crate::places::{Target, entry_words, groups, index, order, place_key, section_key, thread_of};
use crate::search::Search;
use crate::texts;
use crate::win::Window;

/// From this width on the outline stands beside the text; below it opens over the text.
pub(crate) const WIDE: f32 = 900.0;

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
    /// Nothing waits for the person.
    Nothing,
    /// Done waits for the first block.
    Empty,
    /// The place is not in the document any more.
    Gone,
}

/// What holds Done, in the order of the list in the footer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Blocker {
    Empty,
    At(Target),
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
    /// The outline stands beside the text; the view says so.
    pub wide: Cell<bool>,
    /// The person hid the outline beside the text.
    pub hidden: bool,
    /// What had the focus when the outline beside the text was asked for.
    pub rail: Option<Back>,
    /// The outline over the text: open, with what had the focus before. The view closes it when
    /// the window grows wide.
    pub over: RefCell<Option<Back>>,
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

/// What holds Done, in the order [`crate::view::holds`] says it.
pub(crate) fn blockers(r: &Readiness) -> Vec<Blocker> {
    let empty = r.empty.then_some(Blocker::Empty).into_iter();
    let waiting = r.waiting.iter().map(|b| Target::Decision(b.clone()));
    let rewriting = r.rewriting.iter().map(|b| Target::Block(b.clone()));
    let threads = r.open_threads.iter().map(|t| Target::Thread(t.clone()));
    empty
        .chain(waiting.chain(rewriting).chain(threads).map(Blocker::At))
        .collect()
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

    /// What waits for the person, in the order of the page: decisions, answers they have not
    /// looked at, suggestions nobody decided.
    pub(crate) fn attention(&self) -> Vec<Target> {
        let d = &self.snap.document;
        let mut all = order(d);
        all.retain(|t| match t {
            Target::Decision(b) => self.snap.readiness.waiting.contains(b),
            Target::Message(m) => d
                .threads
                .iter()
                .any(|t| t.messages.last().is_some_and(|l| &l.id == m) && self.fresh(t)),
            Target::Suggestion(s) => d
                .suggestion(s)
                .is_some_and(|(_, s)| s.status == SuggestionStatus::Proposed),
            _ => false,
        });
        all
    }

    /// Goes to the next thing that waits for the person: after the place they came to last, or,
    /// when they scrolled away from it, from what the page shows. It goes round.
    pub(crate) fn next_attention(&mut self, tx: &mut Tx) {
        tx.read_elements(|s: &mut Window, all, tx| s.next_from(all, tx));
    }

    fn next_from(&mut self, elements: &[ElementInfo], tx: &mut Tx) {
        let wants = self.attention();
        if wants.is_empty() {
            return self.say(Notice::Nothing, tx);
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
        if let Target::Message(_) = &target
            && let Some(t) = thread_of(d, &target)
        {
            self.look_thread(&t);
        }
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
        self.uncover();
        self.arrive(Some(target));
        tx.focus(focus, true);
        tx.scroll_key_to(line.unwrap_or(show), ABOVE);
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

    fn say(&mut self, what: Notice, tx: &mut Tx) {
        if let Some(back) = self.uncover() {
            back.restore(tx);
        }
        self.nav.notice = Some(what);
        tx.announce(texts::t(self.lang(), what.words()), LiveRegion::Polite);
    }

    /// Goes to blocker `i` of the footer's list, or says why there is no place to go to.
    pub(crate) fn go_blocker(&mut self, i: usize, tx: &mut Tx) {
        match blockers(&self.snap.readiness).into_iter().nth(i) {
            Some(Blocker::At(target)) => self.go(target, tx),
            Some(Blocker::Empty) => self.say(Notice::Empty, tx),
            None => {}
        }
    }

    /// ⌘D and the footer's button: Done, or the first thing that holds it.
    pub(crate) fn finish(&mut self, tx: &mut Tx) {
        let held = !self.snap.readiness.ready() && !self.snap.document.done();
        if held && self.nav.can.attention {
            self.go_blocker(0, tx);
        } else {
            self.done();
        }
    }

    /// The search button: the search takes the way back from the panels it closes.
    pub(crate) fn press_search(&mut self, tx: &mut Tx) {
        let back = self.uncover().unwrap_or_else(|| Back::of(tx));
        self.open_search(back, tx);
    }

    /// Shows or hides the outline: beside the text in a wide window, over it in a narrow one.
    pub(crate) fn toggle_outline(&mut self, tx: &mut Tx) {
        let shown = if self.nav.wide.get() {
            !self.nav.hidden
        } else {
            self.nav.over.get_mut().is_some()
        };
        let back = self.uncover();
        if shown {
            if self.nav.wide.get() {
                self.hide_rail(tx);
            }
            return back.into_iter().for_each(|b| b.restore(tx));
        }
        let back = Some(back.unwrap_or_else(|| Back::of(tx)));
        if self.nav.wide.get() {
            self.nav.hidden = false;
            self.nav.rail = back;
        } else {
            *self.nav.over.get_mut() = back;
        }
        self.nav.revealed = None;
        let entries = self.entries();
        let current = self.nav.current.borrow().clone();
        if let Some(target) = current.or_else(|| entries.first().map(|e| e.target.clone())) {
            tx.focus_when_shown(self.row_key(&target), true);
        }
    }

    fn hide_rail(&mut self, tx: &mut Tx) {
        self.nav.hidden = true;
        let back = self.nav.rail.take();
        // The focus stays where it is, unless it was in the outline.
        if tx.focus_within("outline") {
            match back {
                Some(back) => back.restore(tx),
                None => tx.focus("nav-outline", true),
            }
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

    /// Escape in the outline beside the text hides it, when no panel is over it.
    pub(crate) fn escape_rail(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let panel = self.nav.help.is_some() || self.nav.search.open.is_some() || self.nav.notice.is_some();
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
        if end == self.nav.end && (!by_hand || self.nav.scrolled) {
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
            Some(Notice::Nothing) => !self.attention().is_empty(),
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
