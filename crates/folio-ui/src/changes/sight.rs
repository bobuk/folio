//! When a change counts as read without being opened (SPEC §7): the person did something in the
//! active window after the page showed this version, and then its changed place was on the screen
//! for a whole second. Opening the window, a reload, a window behind others and a page that flies
//! by read nothing.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::time::Duration;

use rune::{ElementInfo, Tx};

use crate::win::Window;

/// How long a change must be on the screen, in seconds.
const READING: f64 = 1.0;
/// After something moved: the frame that shows it is drawn by then.
const SETTLE: f64 = 0.06;
/// A hand that was already on its way does nothing about what came this shortly before.
const BLINK: f64 = 0.15;
/// So much of the height of a line must show.
const LINE: f32 = 8.0;

/// One version of a change on the page.
#[derive(Clone, Debug, PartialEq)]
struct Glance {
    version: String,
    /// The list it came with; the page showed it once it drew that list.
    born: u64,
    /// Since when the page has it, seen or below what the window shows.
    drawn: Option<f64>,
    /// The person had it before them when they last did something.
    known: bool,
    /// When the person first did something with it before them.
    acted: Option<f64>,
    /// Since when it is on the screen without a break.
    seen: Option<f64>,
}

#[derive(Default)]
pub(crate) struct Sight {
    /// The window is the active one; the view says so.
    pub focused: Cell<bool>,
    /// Something of the window covers the page; the view says so.
    pub covered: Cell<bool>,
    /// The number of the list the window has, and of the one the view drew last.
    list: u64,
    drawn: Cell<u64>,
    glances: BTreeMap<String, Glance>,
    /// When to look at the page again.
    due: Option<f64>,
}

impl Sight {
    /// The changes the page shows from now on. The same version goes on as it was.
    pub(super) fn shows<'a>(&mut self, versions: impl Iterator<Item = (&'a String, &'a String)>) {
        self.list += 1;
        let mut was = std::mem::take(&mut self.glances);
        for (block, version) in versions {
            let new = || Glance {
                version: version.clone(),
                born: self.list,
                drawn: None,
                known: false,
                acted: None,
                seen: None,
            };
            let same = was.remove(block).filter(|g| &g.version == version);
            self.glances.insert(block.clone(), same.unwrap_or_else(new));
        }
    }

    /// The view drew the list the window has.
    pub fn draw(&self, focused: bool, covered: bool) {
        self.drawn.set(self.list);
        self.focused.set(focused);
        self.covered.set(covered);
    }

    /// The view drew another page in place of the document: no change of a list that came
    /// meanwhile was before the person.
    pub fn away(&self, focused: bool) {
        self.focused.set(focused);
        self.covered.set(true);
    }

    /// A new frame begins: the last one showed what the view drew.
    pub fn present(&mut self, now: f64) {
        let shown = self.drawn.get();
        for g in self.glances.values_mut().filter(|g| g.born <= shown) {
            g.drawn.get_or_insert(now);
        }
    }

    /// The person had the version of `block` the window has before them when they last did
    /// something.
    pub(super) fn knew(&self, block: &str) -> bool {
        self.glances.get(block).is_some_and(|g| g.known)
    }

    fn look_soon(&mut self, tx: &mut Tx) {
        if self.glances.is_empty() {
            return;
        }
        let due = tx.clock() + SETTLE;
        self.due = Some(self.due.map_or(due, |d| d.min(due)));
        tx.wake_at(due);
    }

    /// The person did something in the window.
    pub fn act(&mut self, tx: &mut Tx) {
        let now = tx.clock();
        for g in self.glances.values_mut() {
            g.known = g.drawn.is_some_and(|d| now - d >= BLINK);
            if g.known {
                g.acted.get_or_insert(now);
            }
        }
        self.look_soon(tx);
    }

    /// The page moved; `by_hand`: the person moved it.
    pub fn moved(&mut self, by_hand: bool, tx: &mut Tx) {
        if by_hand && self.focused.get() {
            self.act(tx);
        } else {
            self.look_soon(tx);
        }
    }

    pub fn focus(&mut self, on: bool, tx: &mut Tx) {
        self.focused.set(on);
        if on {
            return self.look_soon(tx);
        }
        for g in self.glances.values_mut() {
            (g.acted, g.seen) = (None, None);
        }
    }

    /// Takes the look whose time has come.
    fn ripe(&mut self, now: f64) -> bool {
        let ripe = self.due.is_some_and(|d| now >= d);
        if ripe {
            self.due = None;
        }
        ripe && self.focused.get() && self.glances.values().any(|g| g.acted.is_some())
    }

    /// What was on the screen long enough at `now`; `sees` tells whether the page shows a change.
    fn read(&mut self, now: f64, sees: impl Fn(&str) -> bool) -> Vec<(String, String)> {
        let mut next: Option<f64> = None;
        let mut out = Vec::new();
        for (block, g) in &mut self.glances {
            if self.covered.get() || !sees(block) {
                g.seen = None;
                continue;
            }
            let seen = *g.seen.get_or_insert(now);
            let Some(acted) = g.acted else { continue };
            let due = seen.max(acted) + READING;
            if now >= due {
                out.push((block.clone(), g.version.clone()));
            } else {
                next = Some(next.map_or(due, |n| n.min(due)));
            }
        }
        self.due = match (self.due, next) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        out
    }
}

impl Window {
    /// Every poll: looks at the page when it is time to.
    pub(crate) fn poll_sight(&mut self, moved: bool, tx: &mut Tx) {
        if !self.changes.on {
            return;
        }
        if moved {
            self.changes.sight.look_soon(tx);
        }
        let now = tx.clock();
        if self.changes.sight.ripe(now) {
            // The clock of the reader's own `Tx` does not go.
            tx.read_elements(move |s: &mut Window, all, tx| s.look(now, all, tx));
        }
    }

    fn look(&mut self, now: f64, elements: &[ElementInfo], tx: &mut Tx) {
        let shows = |e: &&ElementInfo| {
            let [_, _, w, h] = e.visible;
            w > 0.0 && h > 0.0 && h >= e.rect[3].min(LINE)
        };
        let unread: BTreeMap<&str, bool> = self
            .changes
            .unread
            .iter()
            .map(|u| {
                let block = u.change.block.as_str();
                let lines = u.places.found(block, elements);
                let seen = if lines.is_empty() {
                    let whole = self.whole_key(block);
                    elements
                        .iter()
                        .find(|e| e.key.as_deref() == Some(&whole))
                        .is_some_and(|e| shows(&e))
                } else {
                    lines.iter().any(shows)
                };
                (block, seen)
            })
            .collect();
        let read = self
            .changes
            .sight
            .read(now, |b| unread.get(b).copied().unwrap_or(false));
        if let Some(due) = self.changes.sight.due {
            tx.wake_after(Duration::from_secs_f64((due - now).max(0.0)));
        }
        let told = &self.changes.told;
        let read: Vec<_> = read.into_iter().filter(|r| !told.contains(r)).collect();
        if read.is_empty() {
            return tx.live_only();
        }
        self.read(read);
    }
}
