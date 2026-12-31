//! How the person finishes a document (SPEC §7). Done is written first; then the window closes, or
//! shows the preview of the tasks when the person asked for it. A refusal, a failure to save and
//! words that nobody would keep leave the window open with the reason. What finishes the document
//! elsewhere closes only the window of a review.
//!
//! Also a done document the person may still change: only where the host says so
//! ([`crate::Host::edits_done`]). The document stays done, the window offers no way back to work,
//! and a window opened on it stays open. The host's rules decide what is taken.

use std::sync::Arc;

use folio_core::{DoneHistory, Kind};
use rune::Tx;

use crate::completion::{After, Completed, CompletionDesk};
use crate::motion::Effect;
use crate::texts;
use crate::win::{Window, refusal};

/// After the agent takes away the last thing that held Done, the button of the tasks stands where
/// «Next» was: a press meant for that one does nothing for this long (seconds).
pub const CALM: f64 = 0.4;

/// The way of this window to its end.
#[derive(Default)]
pub(crate) struct Finishing {
    /// The panel that stays after the window ([`crate::Host::completion`]).
    pub desk: Option<Arc<dyn CompletionDesk>>,
    /// Done went through here: the window goes, and closes when it is gone.
    leaving: bool,
    /// It is gone: it closes with this frame.
    pub closed: bool,
    /// Why Done did not go through, or why the window did not close after it.
    pub error: Option<String>,
    /// The reason is words of the person that nobody keeps: it goes when they do.
    words: bool,
    /// Nothing held Done at the last poll.
    ready: bool,
    /// Presses of the buttons that just appeared do nothing until then, on Rune's clock.
    calm: Option<f64>,
    /// The document has steps to make tasks of.
    pub tasks: bool,
}

impl Window {
    /// The document is done and its host lets the person change it.
    pub fn edits_done(&self) -> bool {
        self.snap.document.done() && self.host.edits_done()
    }

    /// The outcome at Done and the changes since, as the host keeps them ([`crate::Host::done_history`]);
    /// for a host's own [`crate::Parts`].
    pub fn done_history(&self) -> Option<DoneHistory> {
        self.host.done_history()
    }

    /// ⌘D and a host's own button: finishes the document when nothing holds it, else goes to the
    /// first thing that does.
    pub fn finish(&mut self, tx: &mut Tx) {
        if !self.settle_choice() {
            return;
        }
        let held = !self.snap.readiness.ready() && !self.snap.document.done();
        if !held {
            self.done();
        } else if self.nav.can.attention {
            self.go_first(tx);
        }
    }

    /// The buttons of the strip. A press right after they appeared was meant for the ones before.
    pub(crate) fn press_done(&mut self, tasks: bool) {
        if self.finishing.calm.is_none() {
            self.complete(tasks);
        }
    }

    /// Finishes a document that nothing holds, and closes the window after it.
    pub fn done(&mut self) {
        self.complete(false);
    }

    /// Makes a choice that waits for a second click. False when the host refused it: its reason is
    /// at the decision, and the document is not finished without it.
    fn settle_choice(&mut self) -> bool {
        let before = self.error.take();
        if self.finish_pick(None) {
            return self.error.is_none();
        }
        self.error = before;
        true
    }

    fn complete(&mut self, tasks: bool) {
        if !self.settle_choice() || !self.snap.readiness.ready() || self.snap.document.done() {
            return;
        }
        if self.held_by_words() {
            return;
        }
        let parts = self.parts();
        let out = match parts.done(self) {
            Some(out) => out.inspect(|()| self.reload()),
            None => {
                let at = (self.clock)();
                let out = self.op_result(Kind::Done { at }, None);
                // The reason stands at the button, where the person looks.
                self.error = None;
                out.map_err(|e| refusal(self.lang(), &e))
            }
        };
        match out {
            Err(why) => self.finishing.error = Some(why),
            Ok(()) if tasks => self.open_tasks(),
            Ok(()) => {
                self.finishing.leaving = true;
                self.motion.start(Effect::Leave, "");
            }
        }
    }

    /// Words the person did not send would go away with the window: the reason says so.
    fn held_by_words(&mut self) -> bool {
        self.keep_typed();
        self.keep_now();
        self.finishing.words = self.loses_words();
        let failed = self.kept.error.as_ref().filter(|_| self.kept.on);
        self.finishing.error = self.finishing.words.then(|| match failed {
            Some(e) => texts::tf(self.lang(), "done_unkept", &[("what", e)]),
            None => texts::t(self.lang(), "done_unsent").to_owned(),
        });
        self.finishing.words
    }

    /// Before the view: closes the window when its document is finished here, or its review is over.
    /// Words that nobody keeps hold it open, with the reason. True when that reason came or went.
    pub(crate) fn poll_done(&mut self, tx: &mut Tx) -> bool {
        self.finishing.closed = false;
        let ready = self.snap.readiness.ready() && !self.snap.document.done();
        let now = tx.clock();
        if !ready {
            self.finishing.calm = None;
        } else if !self.finishing.ready {
            self.finishing.calm = Some(now + CALM);
        }
        self.finishing.ready = ready;
        match self.finishing.calm {
            Some(due) if now < due => tx.wake_at(due),
            _ => self.finishing.calm = None,
        }
        let held = self.finishing.words;
        if !self.finishing.leaving && !self.review_is_over() {
            return held && !self.held_by_words();
        }
        if self.held_by_words() {
            self.motion.stop(Effect::Leave);
            return !held;
        }
        // Nobody sees a hidden window go, and it has no frames to go in.
        if self.motion.at(Effect::Leave, "").is_some() && tx.window_visible() {
            return held;
        }
        if std::mem::take(&mut self.finishing.leaving)
            && let Some(desk) = &self.finishing.desk
        {
            desk.show(Completed {
                title: self.snap.document.meta.title.clone(),
                lang: self.lang(),
                after: match self.host.edits_done() {
                    true => After::Open,
                    false => After::Reopen,
                },
            });
        }
        tx.close_window();
        self.finishing.closed = true;
        held
    }

    /// Before the first poll: a window opened on a ready document has its buttons from the start.
    pub(crate) fn begin_done(&mut self) {
        self.finishing.ready = self.snap.readiness.ready() && !self.snap.document.done();
        self.finishing.desk = self.host.completion();
    }

    /// After a snapshot: a document that is open again may be finished in this window. One that
    /// could not be read says nothing about it.
    pub(crate) fn follow_done(&mut self, was_done: bool) {
        let done = self.snap.document.done() || self.snap.failed();
        self.was_done &= done;
        if was_done && !done {
            self.finishing.leaving = false;
            self.finishing.error = None;
            self.motion.stop(Effect::Leave);
        }
    }

    /// The window of a review has nothing more to show: the document is done since it opened, and
    /// the person is not at its tasks.
    fn review_is_over(&self) -> bool {
        self.options.close_on_done && self.snap.document.done() && !self.was_done && !self.tasks_open()
    }
}
