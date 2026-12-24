//! The state of one window: the host's last snapshot and what the person is doing (a question
//! being written, replies, unfolded threads). A reload replaces only the snapshot, so scroll and
//! typed text stay.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use folio_core::{
    Anchor, CharRange, Content, Error, Kind, MessageId, MessageKind, Op, PartRange, Resolution, SuggestionId, ThreadId,
};
use rune::{TextEdit, TextMark, Tx, Waker};

use folio_look::Saved;

use crate::agent;
use crate::beside::{self, Beside};
use crate::call::{Calling, Panel};
use crate::changes::{self, Changes};
use crate::decision::Waiting;
use crate::edit::Editor;
use crate::history;
use crate::host::{Host, Notify, Snapshot};
use crate::links::Link;
use crate::look::{Look, LookChoice};
use crate::media::Media;
use crate::navigation::{Can, Nav};
use crate::ordinary::Ordinary;
use crate::parts::{NoParts, Parts};
use crate::status::{self, Line};
use crate::tasks::Tasks;
use crate::texts::{self, Lang};
use crate::undo::Undo;
use crate::unfinished::{Kept, Place};

/// How the window starts.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// The language; a host that gives CM's look gives its language too.
    pub lang: Lang,
    /// Close the window once the document is done (`folio review` ends there). A host with
    /// [`Host::tasks`] shows their preview then, and the window closes when the person leaves it.
    pub close_on_done: bool,
    /// The theme, mode and size over CM's look; the default follows CM.
    pub look: LookChoice,
}

/// A question being written: on some words of a block, or on the whole block.
pub struct Composer {
    pub block: String,
    /// The words when it was opened; a reload finds them again in the new text.
    pub anchor: Anchor,
    /// The selected text as drawn, painted while the question is written.
    pub mark: Option<TextMark>,
    /// The selection's box; the composer stands under it. `None` with no `mark`: under the block.
    pub rect: Option<[f32; 4]>,
    pub edit: TextEdit,
    /// The words when they are in one part of a decision, as they were picked: the host checks
    /// them against its document when the question comes.
    pub words: Option<PartRange>,
    /// Why the question was not taken; the typed words stay, and words selected anew take the
    /// place of these.
    pub refused: Option<String>,
    /// A question, unless the person said it is an instruction.
    pub kind: MessageKind,
}

impl Composer {
    /// It stands under its block, not at a selection.
    pub fn under_block(&self) -> bool {
        self.rect.is_none() && self.mark.is_none()
    }
}

/// A refusal of the host, shown where the op was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// The block of the op (a pick shows at its decision); `None`: on top of the page.
    pub at: Option<String>,
    pub text: String,
}

/// Seconds since the Unix epoch.
pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub struct Window {
    pub(crate) host: Box<dyn Host>,
    /// [`Host::document_path`], asked once.
    path: Option<PathBuf>,
    /// [`Host::instructions`], asked once.
    pub(crate) instructions: bool,
    /// The host's own parts of the window ([`Parts`]); none for the standalone window.
    parts: Rc<dyn Parts>,
    pub options: Options,
    pub snap: Snapshot,
    /// CM's look as the host gave it last; CM's defaults when it gives none.
    pub cm: Saved,
    /// Set by the host's notify; the next poll takes a new snapshot.
    dirty: Arc<AtomicBool>,
    /// When the window opened, and the time it draws at (seconds since the epoch).
    pub opened: i64,
    pub now: i64,
    /// The clock; tests set their own.
    pub clock: fn() -> i64,
    pub composer: Option<Composer>,
    /// The last selection made no question (it went over two parts of a decision): why, and
    /// the box it stands under.
    pub hint: Option<(String, Option<[f32; 4]>)>,
    /// A click on an option that may still be the first of a double click.
    pub(crate) waiting: Option<Waiting>,
    /// The person's own words being written on a block: its text, or a decision's own answer.
    pub editor: Option<Editor>,
    /// Reply fields by thread, kept while typed.
    pub replies: BTreeMap<ThreadId, TextEdit>,
    /// The kind of a reply being written, when it is not a question.
    pub reply_kinds: BTreeMap<ThreadId, MessageKind>,
    /// Closed threads the person unfolded.
    pub unfolded: BTreeSet<ThreadId>,
    /// Answers the person has looked at in this window.
    pub looked: BTreeSet<MessageId>,
    pub error: Option<Shown>,
    /// The request to the agent is on the clipboard; false again once the agent is back.
    pub copied: bool,
    /// The last selection box the view saw; the selection handler reads it.
    pub last_rect: Cell<Option<[f32; 4]>>,
    /// The outline, the search and the way to what waits, as far as the host has them.
    pub(crate) nav: Nav,
    /// The pointer is over the question at the selection, or Tab goes into it: when the
    /// selection clears now, the question stays.
    pub(crate) in_ask: bool,
    /// What the agent changed and the person has not read ([`Host::changes`]).
    pub(crate) changes: Changes,
    /// Takes keys typed while no field is open (a field closed between two events).
    pub(crate) scratch: TextEdit,
    /// What was typed and not sent, when the host keeps it ([`Host::unfinished`]).
    pub(crate) kept: Kept,
    /// [`Host::calling`] as it was last.
    pub(crate) calling: Option<Calling>,
    /// What the person is asked before the agent starts.
    pub(crate) panel: Option<Panel>,
    /// Why the host could not start or stop it, in its own words.
    pub(crate) call_error: Option<String>,
    /// The preview of the tasks, where the host has one ([`Host::tasks`]).
    pub(crate) tasks: Option<Tasks>,
    /// Code, diagrams and images, where the host has them ([`Host::code_media`]).
    pub(crate) media: Media,
    /// The threads beside their words, where the host wants them ([`Host::threads_beside`]).
    pub(crate) beside: Beside,
    /// [`Host::history`], asked once.
    pub(crate) can_go_back: bool,
    /// The open history of a block.
    pub(crate) history: Option<history::Open>,
    /// What the person did in this window.
    pub(crate) undo: Undo,
    /// What the host has for ordinary Markdown and clean copies.
    pub(crate) ordinary: Ordinary,
}

impl Window {
    pub fn new(host: impl Host, options: Options) -> Window {
        Window::with_clock(host, options, now_secs)
    }

    pub fn with_clock(host: impl Host, options: Options, clock: fn() -> i64) -> Window {
        let dirty = Arc::new(AtomicBool::new(false));
        let mark = dirty.clone();
        host.watch(Arc::new(move || mark.store(true, Ordering::SeqCst)));
        let tasks = host.tasks().map(Tasks::of);
        if let Some(t) = &tasks {
            let mark = dirty.clone();
            t.watch(Arc::new(move || mark.store(true, Ordering::SeqCst)));
        }
        let now = clock();
        let mut options = options;
        let cm = host
            .look()
            .inspect(|l| options.lang = Lang::of_code(&l.lang))
            .unwrap_or_default();
        let (snap, told) = changes::take(&host);
        let mut w = Window {
            beside: Beside::new(host.threads_beside()),
            can_go_back: host.history(),
            history: None,
            undo: Undo::default(),
            ordinary: Ordinary::of(&host),
            snap,
            cm,
            path: host.document_path(),
            nav: Nav {
                can: Can::of(&host),
                ..Nav::default()
            },
            instructions: host.instructions(),
            calling: host.calling(),
            panel: None,
            call_error: None,
            tasks,
            media: Media::of(&host),
            host: Box::new(host),
            parts: Rc::new(NoParts),
            options,
            dirty,
            opened: now,
            now,
            clock,
            composer: None,
            hint: None,
            waiting: None,
            editor: None,
            replies: BTreeMap::new(),
            reply_kinds: BTreeMap::new(),
            unfolded: BTreeSet::new(),
            looked: BTreeSet::new(),
            error: None,
            copied: false,
            last_rect: Cell::new(None),
            in_ask: false,
            changes: Changes::default(),
            scratch: TextEdit::new(""),
            kept: Kept::default(),
        };
        w.read_kept();
        w.take_changes(told, None);
        w.follow_tasks(true);
        w
    }

    /// The window with a host's own parts.
    pub fn with_parts(mut self, parts: impl Parts) -> Window {
        self.parts = Rc::new(parts);
        self
    }

    /// The host's parts (a clone of the handle: call them with the window borrowed).
    pub fn parts(&self) -> Rc<dyn Parts> {
        self.parts.clone()
    }

    /// The look as the host wants its page ([`Host::restyle`]).
    pub(crate) fn restyle(&self, look: Look) -> Look {
        self.host.restyle(look)
    }

    /// The host takes questions on the parts of a decision ([`Host::decision_parts`]).
    pub(crate) fn decision_parts(&self) -> bool {
        self.host.decision_parts()
    }

    pub fn lang(&self) -> Lang {
        self.options.lang
    }

    /// Wakes the window when the host notifies (from any thread), and tells the parts.
    pub fn start(&mut self, waker: Waker) {
        let dirty = self.dirty.clone();
        let wake = waker.clone();
        let tell: Notify = Arc::new(move || {
            dirty.store(true, Ordering::SeqCst);
            wake();
        });
        if let Some(t) = &self.tasks {
            t.watch(tell.clone());
        }
        self.host.watch(tell);
        self.media.wake_with(waker.clone());
        self.parts.start(waker);
    }

    /// Takes a new snapshot when the host said something changed; moves the clock. True when
    /// the view must be built again.
    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        self.changes.sight.present(tx.clock());
        let now = (self.clock)();
        let ticked = now != self.now;
        self.now = now;
        // Before a new snapshot: what the person typed in this frame is kept first.
        let kept = self.keep_typed() | self.keep_again(tx);
        let picked = self.finish_pick(Some(tx.clock()));
        let moved = self.dirty.swap(false, Ordering::SeqCst);
        if moved {
            self.reload();
        }
        if self.review_is_over() {
            tx.close_window();
        }
        // A run may end with no change the host can tell of (its process was killed).
        let called = ticked && self.calling.is_some() && self.reread_calling();
        let line = self.agent_line();
        let mut threads = self.snap.document.threads.iter();
        let waits = line.is_some()
            || self.run().is_some()
            || threads.any(|t| t.awaits_answer() || t.open_instructions().next().is_some());
        if waits {
            // The statuses age with no change of a file: «агент отвечает» turns into «в
            // очереди» after two minutes, a silent reader into one that stopped.
            tx.wake_after(std::time::Duration::from_secs(5));
        }
        self.copied &= line.is_some_and(|l| l.needs_person());
        self.poll_sight(moved, tx);
        let parts = self.parts();
        let theirs = parts.poll(self, moved, tx);
        let made = self.poll_media(tx);
        moved || picked || (ticked && waits) || called || theirs || kept || made
    }

    /// A new snapshot; the composer's words are found again in the new text.
    pub fn reload(&mut self) {
        let was = self.order();
        let (snap, told) = changes::take(&*self.host);
        let old = std::mem::replace(&mut self.snap, snap);
        self.take_changes(told, Some(&old.document));
        self.keep_change_place(&was);
        self.beside.reload(&self.snap.document);
        let old_lang = self.lang();
        self.follow_tasks(old.document.done());
        self.reread_calling();
        if let Some(l) = self.host.look() {
            self.options.lang = Lang::of_code(&l.lang);
            self.cm = l;
        }
        if let Some(c) = &mut self.composer
            && let Some(b) = self.snap.document.block(&c.block)
        {
            let text = b.text();
            let now = match (&c.words, c.anchor.resolve(&text)) {
                (Some(words), _) => words.find(b).ok().map(|(_, a)| a),
                (None, Resolution::Resolved { start, end }) => Anchor::capture(&c.block, &text, start, end),
                _ => None,
            };
            if let Some(a) = now {
                c.anchor = a;
            }
        }
        self.reload_history();
        self.reload_undo();
        self.reload_ordinary();
        self.media.look_again();
        self.read_kept();
        self.reload_nav(&old.document, &was, old_lang);
    }

    /// The person's op, through the host. A refusal shows at `at` (or on top); a success
    /// clears the last refusal.
    pub fn op(&mut self, kind: Kind, at: Option<String>) -> bool {
        self.op_result(kind, at).is_ok()
    }

    /// [`Window::op`] with the host's refusal.
    pub fn op_result(&mut self, kind: Kind, at: Option<String>) -> Result<(), Error> {
        let out = self.host.act(Op::person(kind));
        self.error = out.as_ref().err().map(|e| Shown {
            at,
            text: refusal(self.lang(), e),
        });
        let out = out.map(|done| self.did(done));
        self.reload();
        out
    }

    /// A press on a link in the words: the host's parts first; else a written link opens in the
    /// browser, and a place in a file with the system's opener from the host's files root.
    pub fn follow(&mut self, link: &Link, tx: &mut Tx) {
        let parts = self.parts();
        if parts.open_link(self, link, tx) {
            return;
        }
        match link {
            Link::Url(url) => {
                let _ = tx.open_url(url);
            }
            Link::File(f) => {
                if let Some(root) = self.host.files_root() {
                    let _ = tx.open_path(root.join(&f.path));
                }
            }
        }
    }

    /// Where the agent finds the document, when it follows it with folio's commands.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// What the window says about the agent now ([`status::line`]).
    pub fn agent_line(&self) -> Option<Line> {
        self.path()?;
        status::line(&self.snap.document, &self.snap.agent, self.opened, self.now)
    }

    /// Puts the request to go on with the document on the clipboard; it sends nothing.
    pub fn copy_request(&mut self, tx: &mut Tx) {
        if let Some(words) = agent::request(self) {
            tx.copy_then(words, |s: &mut Window, done, _| s.copied = done.is_ok());
        }
    }

    /// The open field of a kind: `ask`, or `reply` of a thread.
    pub fn field(&mut self, thread: Option<&ThreadId>) -> &mut TextEdit {
        match thread {
            None => match self.composer.as_mut() {
                Some(c) => &mut c.edit,
                None => &mut self.scratch,
            },
            Some(t) => self.replies.entry(t.clone()).or_insert_with(|| TextEdit::new("")),
        }
    }

    /// Opens the composer on the whole block.
    pub fn ask_block(&mut self, block: &str, tx: &mut Tx) {
        self.ask_under_block(Place::Ask(Anchor::whole(block)), tx);
    }

    /// Opens the composer under the block of `place`, for a question on a whole thing of it.
    pub(crate) fn ask_under_block(&mut self, place: Place, tx: &mut Tx) {
        if self.asking() && !self.kept.on {
            return;
        }
        self.close_ask();
        self.open_ask(place, None, None);
        tx.focus("ask-field", false);
        // It opens under the block, maybe below what the window shows.
        tx.scroll_into_view("ask-inline");
    }

    /// A question has words typed in it.
    pub(crate) fn asking(&self) -> bool {
        self.composer.as_ref().is_some_and(|c| !c.edit.text.trim().is_empty())
    }

    /// Sends the question being written: an Ask on its words where they are now.
    pub fn send_ask(&mut self) {
        self.keep_typed();
        let Some(c) = self.composer.take() else { return };
        let text = c.edit.text.trim().to_owned();
        if c.words.is_some() {
            return self.send_part(c, text);
        }
        let range = match self.snap.document.block(&c.block) {
            Some(b) => match c.anchor.resolve(&b.text()) {
                Resolution::WholeBlock => Ok(None),
                Resolution::Resolved { start, end } => Ok(Some(CharRange { start, end })),
                Resolution::Ambiguous { count } => {
                    Err(texts::tf(self.lang(), "why_ambiguous", &[("n", &count.to_string())]))
                }
                Resolution::Orphaned => Err(texts::t(self.lang(), "why_orphaned").to_owned()),
            },
            None => Err(texts::t(self.lang(), "why_orphaned").to_owned()),
        };
        let range = match range {
            Ok(r) if !text.is_empty() => r,
            Ok(_) => {
                self.composer = Some(c);
                return;
            }
            Err(why) => {
                self.error = Some(Shown { at: None, text: why });
                self.composer = Some(c);
                return;
            }
        };
        let kind = Kind::Ask {
            thread: None,
            block: c.block.clone(),
            range,
            text,
            kind: c.kind,
        };
        if !self.op(kind, None) {
            self.composer = Some(c);
        } else if let Some(rec) = self.kept.ask.take() {
            self.forget(&rec.place);
        }
    }

    /// Sends a question on words of one part as they were picked. The host looks for them in the
    /// document it has now; refused, the question stays in its field with the reason.
    fn send_part(&mut self, mut c: Composer, text: String) {
        let Some(words) = c.words.clone().filter(|_| !text.is_empty()) else {
            self.composer = Some(c);
            return;
        };
        let kind = Kind::AskPart {
            thread: None,
            block: c.block.clone(),
            words,
            text,
            kind: c.kind,
        };
        if let Err(e) = self.op_result(kind, None) {
            self.error = None;
            c.refused = Some(match e.rule().starts_with("part.") {
                true => texts::t(self.lang(), "part_moved").to_owned(),
                false => refusal(self.lang(), &e),
            });
            self.composer = Some(c);
        } else if let Some(rec) = self.kept.ask.take() {
            self.forget(&rec.place);
        }
    }

    pub fn send_reply(&mut self, thread: &ThreadId) {
        self.keep_typed();
        let Some(edit) = self.replies.get(thread) else { return };
        let text = edit.text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        if self.op(
            Kind::Reply {
                thread: thread.clone(),
                text,
                kind: self.kind_of_field(Some(thread)),
            },
            None,
        ) {
            self.replies.remove(thread);
            self.reply_kinds.remove(thread);
            self.forget(&Place::Reply(thread.clone()));
            self.look_thread(thread);
        }
    }

    /// Picks option `i` of a decision, made on its current version. The person's own current
    /// choice again changes nothing. The option the agent chose is confirmed where the agent
    /// follows the choices; a host that watches its agent itself (CM) takes that only from a
    /// decision that waits.
    pub fn pick(&mut self, block: &str, i: usize) {
        let Some(b) = self.snap.document.block(block) else {
            return;
        };
        let Content::Decision(d) = &b.content else { return };
        let settled = if self.path.is_some() {
            d.confirmed()
        } else {
            !d.needs_person()
        };
        if d.chosen == Some(i) && d.own.is_none() && settled {
            return;
        }
        let kind = Kind::Pick {
            block: block.to_owned(),
            option: i,
            base: Some(b.content_version()),
        };
        self.op(kind, Some(block.to_owned()));
    }

    pub fn accept(&mut self, id: &SuggestionId) {
        let Some((_, s)) = self.snap.document.suggestion(id) else {
            return;
        };
        let kind = Kind::Accept {
            suggestion: id.clone(),
            base: s.base,
        };
        self.op(kind, None);
    }

    pub fn done(&mut self) {
        self.finish_pick(None);
        if self.snap.readiness.ready() && !self.snap.document.done() {
            let at = (self.clock)();
            self.op(Kind::Done { at }, None);
        }
    }

    /// A field has text not sent yet.
    pub fn unsent(&self) -> bool {
        self.asking()
            || self.replies.values().any(|e| !e.text.trim().is_empty())
            || self.editor.as_ref().is_some_and(|e| e.edit.text != e.start)
    }
}

/// What the host has now. Where the threads stand beside their words, the window draws them where
/// those words are now; the host's document stays as it is.
pub(crate) fn snapshot(host: &dyn Host) -> Snapshot {
    let mut snap = host.snapshot();
    if host.threads_beside() {
        beside::arrange(&mut snap.document);
    }
    snap
}

/// A refusal in the person's words; the rule's own words for the rest.
fn refusal(lang: Lang, e: &Error) -> String {
    let what = match e {
        Error::Stale { .. } => texts::t(lang, "why_stale").to_owned(),
        other => other.to_string(),
    };
    texts::tf(lang, "error", &[("what", &what)])
}
