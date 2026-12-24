//! Notifications about what the agent did while the person was elsewhere (SPEC §7.1), for a host
//! that has them ([`crate::Host::notifications`]). The window compares each good snapshot with the
//! last good one, gathers what came within two seconds into one notification, and says what waits
//! for the person, for the app's badge. How a notification gets to the system, where the mode is
//! kept and what the other windows count is the host's. Without a desk there is no control, no
//! handler and no call.

mod events;
mod panel;

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use folio_core::{ContentVersion, MessageId, SuggestionId, ThreadId};
use rune::Tx;

use crate::host::{Notify, Snapshot};
use crate::places::Target;
use crate::texts;
use crate::win::Window;
use events::{Event, Finished};

pub(crate) use events::fresh;
pub(crate) use panel::{button, panel};

/// How long a notification waits for more to say, in seconds from the first event.
pub const GATHER: f64 = 2.0;

/// The most characters of a title.
const TITLE: usize = 80;

/// What the person wants to hear of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum NotificationMode {
    /// Waiting decisions, answers and finished edits.
    All,
    /// Waiting decisions and answers to the person's questions.
    #[default]
    Needed,
    /// Nothing, and no badge.
    Nothing,
}

impl NotificationMode {
    pub const EVERY: [NotificationMode; 3] = [
        NotificationMode::All,
        NotificationMode::Needed,
        NotificationMode::Nothing,
    ];

    /// The name a host keeps it by.
    pub fn code(self) -> &'static str {
        match self {
            NotificationMode::All => "all",
            NotificationMode::Needed => "needed",
            NotificationMode::Nothing => "nothing",
        }
    }

    pub fn of_code(code: &str) -> Option<NotificationMode> {
        NotificationMode::EVERY.into_iter().find(|m| m.code() == code)
    }
}

/// A place a notification leads to, by the document's own ids. As text (`decision:store`) it goes
/// through the system and through a host's files.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NotificationTarget {
    /// A decision that waits.
    Decision(String),
    /// An answer of the agent.
    Message(MessageId),
    Suggestion(SuggestionId),
    /// A block the agent rewrote, or the decision it finished with.
    Edit(String),
}

impl fmt::Display for NotificationTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotificationTarget::Decision(b) => write!(f, "decision:{b}"),
            NotificationTarget::Message(m) => write!(f, "message:{}", String::from(m.clone())),
            NotificationTarget::Suggestion(s) => write!(f, "suggestion:{s}"),
            NotificationTarget::Edit(b) => write!(f, "edit:{b}"),
        }
    }
}

impl FromStr for NotificationTarget {
    type Err = String;
    fn from_str(s: &str) -> Result<NotificationTarget, String> {
        let bad = || format!("{s} is not a place of a notification");
        let (kind, id) = s.split_once(':').filter(|(_, id)| !id.is_empty()).ok_or_else(bad)?;
        Ok(match kind {
            "decision" => NotificationTarget::Decision(id.to_owned()),
            "message" => NotificationTarget::Message(id.parse().map_err(|_| bad())?),
            "suggestion" => NotificationTarget::Suggestion(id.parse().map_err(|_| bad())?),
            "edit" => NotificationTarget::Edit(id.to_owned()),
            _ => return Err(bad()),
        })
    }
}

/// One notification: ready words, and the places it is about, the one to open first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    /// The title of the document, or the name of its file.
    pub title: String,
    pub body: String,
    pub targets: Vec<NotificationTarget>,
}

/// What waits for the person in one document. The app's badge is how many different ones there
/// are in all open documents.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Waits {
    pub decisions: BTreeSet<String>,
    /// Open threads that end with an answer the person has not looked at ([`Window::fresh`]).
    pub threads: BTreeSet<ThreadId>,
}

/// Why no notification comes, though the person wants them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationTrouble {
    /// The person or their system does not let folio notify.
    Denied,
    /// There is no service for it here.
    Unavailable,
}

/// Brings the window to the front with a token of the system, from any thread.
pub type Raise = Arc<dyn Fn(String) + Send + Sync>;

/// The host's side. Every call returns at once and none may fail loudly: a notification that
/// cannot be shown must not stop reading, editing or saving.
pub trait NotificationDesk: Send + Sync + 'static {
    /// Kept across launches; asked often.
    fn mode(&self) -> NotificationMode;
    /// Keeps the mode for every window; else why it is not kept.
    fn set_mode(&self, mode: NotificationMode) -> Result<(), String>;
    /// Shows one notification of this document.
    fn deliver(&self, n: &Notification);
    /// What waits in this document now. The window says it when it opens and after every change;
    /// nothing waits once it closes, or in the mode [`NotificationMode::Nothing`].
    fn waits(&self, waits: &Waits);
    /// Calls `notify`, from any thread, when a notification of this document was pressed, or the
    /// mode or the trouble changed.
    fn watch(&self, notify: Notify);
    /// The places of a pressed notification, once. The window comes to the front and goes to the
    /// first one that still is there.
    fn pressed(&self) -> Option<Vec<NotificationTarget>>;
    /// For each block the number of the agent's last edit of it, one count for the document that only
    /// grows; the person's edits have none. The window asks before it reads a snapshot, so a number
    /// may come later than the words. `None`: the host has no such count, and a block is the agent's
    /// while [`folio_core::Block::seen`] is false.
    fn agent_edits(&self) -> Option<BTreeMap<String, u64>> {
        None
    }
    fn trouble(&self) -> Option<NotificationTrouble> {
        None
    }
    /// The system has settings of folio's notifications to open.
    fn has_settings(&self) -> bool {
        false
    }
    fn open_settings(&self) {}
    /// Called on the window's thread after `watch` told of something: the time to set again what
    /// the system takes only from there.
    fn refresh(&self) {}
    /// How to bring the window to the front with a token of the system (Wayland gives one with a
    /// press, and lets no window come forward without it).
    fn raise_by(&self, raise: Raise) {
        let _ = raise;
    }
    /// The window is closed: nothing of it waits, and no press comes to it.
    fn close(&self) {}
}

/// Events that go out together.
struct Batch {
    due: f64,
    events: Vec<Event>,
}

/// An event with the choices a revision belongs to.
type Found = (Event, Vec<(String, i64)>);

/// The desk, and what the window knows for it.
struct Watch {
    desk: Arc<dyn NotificationDesk>,
    mode: NotificationMode,
    trouble: Option<NotificationTrouble>,
    /// The desk said something changed.
    stirred: Arc<AtomicBool>,
    /// The last snapshot that was read well.
    base: Option<Snapshot>,
    known: BTreeSet<Finished>,
    /// The edits of the agent as they were before the snapshot that comes now.
    edits: Option<BTreeMap<String, u64>>,
    /// The last edit of the agent that was looked at.
    edit: u64,
    /// Changes the host does not say whose they are yet, with the version of their block.
    unsure: Vec<(Found, Option<ContentVersion>)>,
    /// Found since the last poll, with the choices each revision belongs to.
    found: Vec<Found>,
    batch: Option<Batch>,
    /// Choices whose revisions the person was told of: that they are finished is no news.
    told: BTreeSet<(String, i64)>,
    revised: BTreeSet<(String, i64)>,
    waits: Option<Waits>,
    pressed: Option<Vec<NotificationTarget>>,
    open: bool,
    error: Option<String>,
}

#[derive(Default)]
pub(crate) struct Notifications {
    watch: Option<Watch>,
    /// The window is the active one; the view and its handler say so.
    focused: Cell<bool>,
    /// The page was drawn: there is something to go to.
    drawn: Cell<bool>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.desk.close();
    }
}

impl Watch {
    /// A new snapshot. One that could not be read changes nothing here.
    fn see(&mut self, s: &Snapshot) {
        if s.failed() {
            return;
        }
        let version = |e: &Event| s.document.block(e.block()?).map(|b| b.content_version());
        // Of a block that changed again the new change is found below.
        let mut maybe = std::mem::take(&mut self.unsure);
        maybe.retain(|((e, _), v)| version(e) == *v);
        if let Some(old) = &self.base {
            for e in events::between(old, s, &self.known) {
                let choices = match &e {
                    Event::Edited(b) => events::choices_of(old, s, b),
                    _ => Vec::new(),
                };
                let v = version(&e);
                maybe.retain(|((was, _), _)| *was != e);
                maybe.push(((e, choices), v));
            }
        }
        for (found, v) in maybe {
            let block = found.0.block().and_then(|id| s.document.block(id));
            match (block, &self.edits) {
                (Some(b), Some(edits)) if edits.get(&b.id).is_none_or(|n| *n <= self.edit) => {
                    self.unsure.push((found, v));
                }
                (Some(b), None) if b.seen => {}
                _ => self.found.push(found),
            }
        }
        let last = self.edits.iter().flatten().map(|(_, n)| *n).max();
        self.edit = self.edit.max(last.unwrap_or(0));
        self.known.extend(events::finished(s));
        self.base = Some(s.clone());
    }

    /// Puts what was found into the batch, or into a new one that begins `now`.
    fn gather(&mut self, now: f64) {
        for (e, choices) in std::mem::take(&mut self.found) {
            if !e.told_in(self.mode) {
                continue;
            }
            self.revised.extend(choices);
            let batch = self.batch.get_or_insert_with(|| Batch {
                due: now + GATHER,
                events: Vec::new(),
            });
            batch.events.push(e);
        }
    }

    /// The person is at the window: they see it all.
    fn drop_batch(&mut self) {
        self.batch = None;
        self.found.clear();
        self.revised.clear();
    }

    /// The batch, when its time has come: what of it still is so, in the mode of now.
    fn due(&mut self, now: f64, s: &Snapshot, looked: &BTreeSet<MessageId>) -> Vec<NotificationTarget> {
        let Some(batch) = self.batch.take_if(|b| b.due <= now) else {
            return Vec::new();
        };
        self.told.append(&mut self.revised);
        let told = |e: &Event| matches!(e, Event::Completed { block, at } if self.told.contains(&(block.clone(), *at)));
        let still = batch.events.iter().filter(|e| e.told_in(self.mode) && !told(e));
        let targets = still.filter(|e| e.stands(s, looked)).map(Event::target);
        events::in_order(&s.document, targets)
    }
}

impl Notifications {
    /// Made before the first snapshot is read; that one is silent.
    pub fn of(desk: Option<Arc<dyn NotificationDesk>>) -> Notifications {
        let watch = desk.map(|desk| Watch {
            mode: desk.mode(),
            trouble: desk.trouble(),
            edits: desk.agent_edits(),
            desk,
            stirred: Arc::default(),
            base: None,
            known: BTreeSet::new(),
            edit: 0,
            unsure: Vec::new(),
            found: Vec::new(),
            batch: None,
            told: BTreeSet::new(),
            revised: BTreeSet::new(),
            waits: None,
            pressed: None,
            open: false,
            error: None,
        });
        Notifications {
            watch,
            ..Notifications::default()
        }
    }

    /// The host has notifications.
    pub fn on(&self) -> bool {
        self.watch.is_some()
    }

    /// Wakes the window when the desk has something for it.
    pub fn start(&self, wake: Notify) {
        if let Some(w) = &self.watch {
            let stirred = w.stirred.clone();
            // A press may be there already: the window was opened by it.
            stirred.store(true, Ordering::SeqCst);
            w.desk.watch(Arc::new(move || {
                stirred.store(true, Ordering::SeqCst);
                wake();
            }));
        }
    }

    /// A snapshot is read next.
    pub fn ahead(&mut self) {
        if let Some(w) = &mut self.watch {
            w.edits = w.desk.agent_edits();
        }
    }

    pub fn see(&mut self, s: &Snapshot) {
        if let Some(w) = &mut self.watch {
            w.see(s);
        }
    }

    /// The view drew the page in a window that is `focused`.
    pub fn drew(&self, focused: bool) {
        self.focused.set(focused);
        self.drawn.set(true);
    }

    /// The window became the active one, or is no more.
    pub fn focus(&mut self, on: bool) {
        self.focused.set(on);
        if let Some(w) = self.watch.as_mut().filter(|_| on) {
            w.drop_batch();
        }
    }
}

/// The words of a title on one line.
fn one_line(title: &str) -> String {
    let words = title.split_whitespace().collect::<Vec<_>>().join(" ");
    match words.char_indices().nth(TITLE) {
        Some((at, _)) => format!("{}…", words[..at].trim_end()),
        None => words,
    }
}

impl Window {
    /// After the snapshot of this frame. True when the page must be drawn anew.
    pub(crate) fn poll_notifications(&mut self, tx: &mut Tx) -> bool {
        let active = self.notifications.focused.get() && tx.window_visible();
        let name = self.notification_title();
        let lang = self.lang();
        let Some(w) = &mut self.notifications.watch else {
            return false;
        };
        let mut changed = false;
        if w.stirred.swap(false, Ordering::SeqCst) {
            let now = (w.desk.mode(), w.desk.trouble());
            changed = now != (w.mode, w.trouble);
            (w.mode, w.trouble) = now;
            w.desk.refresh();
            w.pressed = w.desk.pressed().or(w.pressed.take());
        }
        let now = tx.clock();
        if active {
            w.drop_batch();
        } else {
            // A document that cannot be read says nothing about what still is so: the batch waits for
            // the next good snapshot, and that one wakes the window.
            let readable = !self.snap.failed();
            let targets = match readable {
                true => w.due(now, &self.snap, &self.looked),
                false => Vec::new(),
            };
            if !targets.is_empty() {
                w.desk.deliver(&Notification {
                    title: name,
                    body: events::summary(&self.snap.document, &targets, lang),
                    targets,
                });
                // The first one asks the person for the permission, or learns that there is none.
                w.stirred.store(true, Ordering::SeqCst);
            }
            w.gather(now);
            if let Some(b) = w.batch.as_ref().filter(|_| readable) {
                tx.wake_at(b.due);
            }
        }
        if !self.snap.failed() {
            let waits = match w.mode {
                NotificationMode::Nothing => Waits::default(),
                _ => events::waits(&self.snap, &self.looked),
            };
            if w.waits.as_ref() != Some(&waits) {
                w.desk.waits(&waits);
                w.waits = Some(waits);
            }
        }
        self.follow_press(tx) || changed
    }

    /// The title of the document, else the name of its file.
    fn notification_title(&self) -> String {
        if !self.notifications.on() {
            return String::new();
        }
        let title = self.snap.document.meta.title.as_deref().map(one_line);
        let title = title.filter(|t| !t.is_empty());
        let name = || Some(one_line(&self.path()?.file_name()?.to_string_lossy()));
        title
            .or_else(name)
            .unwrap_or_else(|| texts::t(self.lang(), "untitled").to_owned())
    }

    /// Comes to the front for a pressed notification and goes to the first place of it that still
    /// is there. What the person was typing stays. False when none was pressed.
    fn follow_press(&mut self, tx: &mut Tx) -> bool {
        let drawn = self.notifications.drawn.get();
        let Some(w) = &mut self.notifications.watch else {
            return false;
        };
        if w.pressed.is_none() {
            return false;
        }
        if !drawn {
            // The window just opened: the page comes first.
            tx.wake_after(std::time::Duration::ZERO);
            return false;
        }
        tx.focus_window("main");
        w.drop_batch();
        if self.snap.failed() {
            // Nothing can be looked up now; the next good snapshot leads there.
            return false;
        }
        let targets = w.pressed.take().unwrap_or_default();
        // The preview of the tasks is over the page of a finished document.
        if self.tasks_open() {
            return true;
        }
        let there = targets.into_iter().filter(|t| t.stands(&self.snap, &self.looked));
        let Some(first) = events::in_order(&self.snap.document, there).into_iter().next() else {
            return true;
        };
        self.media.open = None;
        let place = match first {
            NotificationTarget::Decision(b) => Target::Decision(b),
            NotificationTarget::Edit(b) => Target::Block(b),
            NotificationTarget::Suggestion(s) => Target::Suggestion(s),
            NotificationTarget::Message(m) => {
                self.look_thread(&m.thread.clone());
                Target::Message(m)
            }
        };
        self.go(place, tx);
        true
    }

    /// What the person wants to hear of; `None` where the host has no notifications.
    pub fn notification_mode(&self) -> Option<NotificationMode> {
        self.notifications.watch.as_ref().map(|w| w.mode)
    }

    /// Keeps the mode. When the host cannot, the mode stays as it was, and the panel says why.
    pub fn set_notification_mode(&mut self, mode: NotificationMode) {
        if let Some(w) = &mut self.notifications.watch {
            w.error = w.desk.set_mode(mode).err();
            w.mode = w.desk.mode();
        }
    }

    pub fn toggle_notifications(&mut self) {
        if let Some(w) = &mut self.notifications.watch {
            w.open = !w.open;
            w.error = None;
            w.trouble = w.desk.trouble();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_and_a_place_come_back_from_their_text() {
        for m in NotificationMode::EVERY {
            assert_eq!(NotificationMode::of_code(m.code()), Some(m));
        }
        assert_eq!(NotificationMode::of_code("loud"), None);
        for t in ["decision:store", "message:t0001.2", "suggestion:s0001", "edit:a:b"] {
            assert_eq!(t.parse::<NotificationTarget>().unwrap().to_string(), t);
        }
        for t in ["", "store", "decision:", "message:x", "file:/etc"] {
            assert!(t.parse::<NotificationTarget>().is_err(), "{t}");
        }
    }

    #[test]
    fn a_title_is_one_short_line() {
        assert_eq!(one_line(" A plan\n for  notes "), "A plan for notes");
        assert_eq!(one_line(&"ж".repeat(200)).chars().count(), TITLE + 1);
    }
}
