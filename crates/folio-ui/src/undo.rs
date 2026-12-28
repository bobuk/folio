//! ⌘Z outside a text field (SPEC §7): it takes back the last thing the person did in this window,
//! then the one before. The host says what that would do and what the agent did about it since:
//! with no such reaction it is done at once, else the person sees the exact result first. The
//! window's list is its own: another window, or this one opened again, has none of it.

use folio_core::{Action, ActionKind, Over, Passage, Preview, Reaction, Revert, Stopped};
use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col, row};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::agent;
use crate::changes::compare::Comparison;
use crate::changes::parts;
use crate::history::{effects, title, why};
use crate::host::Applied;
use crate::look::Look;
use crate::panels::control;
use crate::parts::scroll_to;
use crate::say::text;
use crate::win::Window;

#[derive(Default)]
pub(crate) struct Undo {
    /// What the person did here, the last one at the end.
    done: Vec<Action>,
    pub panel: Option<Panel>,
    /// Why the host could not save the versions of the last write.
    pub unsaved: Option<String>,
}

/// What stands over the line of the agent.
pub(crate) enum Panel {
    /// The person decides: this would happen.
    Ask {
        action: Box<Action>,
        seen: Box<Preview>,
        moved: bool,
    },
    /// Nothing was written, for this reason; the words are what the action left and what is there.
    Stopped {
        action: Box<Action>,
        why: String,
        words: Option<Comparison>,
    },
    /// One line.
    Note(String),
}

/// An action in words.
pub(crate) fn action_words(a: ActionKind, look: Look) -> String {
    look.tr(action_key(a))
}

fn action_key(a: ActionKind) -> &'static str {
    match a {
        ActionKind::Pick => "act_pick",
        ActionKind::Own => "act_own",
        ActionKind::Edit => "act_edit",
        ActionKind::Restore => "act_restore",
        ActionKind::Close => "act_close",
        ActionKind::Accept => "act_accept",
    }
}

impl Window {
    /// The person's op is written: it may be taken back, and its versions may be missing. A change
    /// of a done document is not: the host keeps it in the history of the document.
    pub(crate) fn did(&mut self, done: Applied) {
        let back = done.action.filter(|_| done.changes.done_edit.is_none());
        self.undo.done.extend(back);
        self.undo.unsaved = done.unsaved;
    }

    /// The action with its place: «выбор варианта, «Где хранить»».
    fn action_at(&self, a: &Action) -> String {
        let what = self.say_in(action_key(a.kind));
        let place = agent::name(&self.snap.document, &a.block, self.media.on);
        crate::texts::tf(self.lang(), "act_in", &[("what", &what), ("where", &place)])
    }

    /// ⌘Z, and Esc for the panel, where the host can take actions back. A focused field keeps its
    /// own ⌘Z; ⇧⌘Z does nothing: there is no redo.
    pub(crate) fn undo_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        // Under an open picture the person would not see what goes back.
        if !self.can_go_back || self.media.open.is_some() {
            return false;
        }
        let ours = tx.focused().is_none_or(|k| k.starts_with("undo-"));
        if ev.key == Key::Escape && ours && self.undo.panel.is_some() {
            self.undo.panel = None;
            return true;
        }
        if !ev.is_command('z') || ev.mods.shift || ev.mods.alt || tx.text_focused() {
            return false;
        }
        self.undo_last(tx);
        true
    }

    /// Takes back the last action, or asks first.
    fn undo_last(&mut self, tx: &mut Tx) {
        // A click that still may become a double one is an action too.
        self.finish_pick(None);
        if matches!(self.undo.panel, Some(Panel::Ask { .. })) {
            // The question is on the screen: the answer is a button.
            return;
        }
        let Some(a) = self.undo.done.last().cloned() else {
            self.undo.panel = Some(Panel::Note(self.say_in("undo_empty")));
            return;
        };
        match self.host.preview(&Revert::Undo(Box::new(a.clone()))) {
            Ok(seen) if seen.asks() => {
                self.undo.panel = Some(Panel::Ask {
                    action: Box::new(a),
                    seen: Box::new(seen),
                    moved: false,
                })
            }
            Ok(seen) => self.take_back(a, &seen, tx),
            Err(e) => self.stopped(a, e),
        }
    }

    /// The person saw `seen` and wants it, or there was nothing to ask about.
    fn take_back(&mut self, a: Action, seen: &Preview, tx: &mut Tx) {
        match self.host.revert(&Revert::Undo(Box::new(a.clone())), seen) {
            Ok(done) => {
                // An undo is a change of its own, and no action to undo.
                self.undo.done.retain(|x| x != &a);
                self.undo.unsaved = done.unsaved;
                self.error = None;
                let what = self.action_at(&a);
                let words = crate::texts::tf(self.lang(), "undo_did", &[("what", &what)]);
                self.undo.panel = Some(Panel::Note(words));
                scroll_to(tx, &a.block);
            }
            Err(e) => self.stopped(a, e),
        }
        self.reload();
    }

    fn stopped(&mut self, a: Action, e: Stopped) {
        let action = Box::new(a);
        self.undo.panel = Some(match e {
            Stopped::Moved(seen) => Panel::Ask {
                action,
                seen,
                moved: true,
            },
            Stopped::Over(over) => {
                let Over { why: e, left, now } = *over;
                let differ = |a: &Passage, b: &Passage| !a.reads_as(b);
                let both = left.as_ref().zip(now.as_ref()).filter(|(a, b)| differ(a, b));
                Panel::Stopped {
                    action,
                    why: why(&e, |key| self.say_in(key)),
                    words: both.map(|(a, b)| Comparison::of(Some(a), Some(b))),
                }
            }
            Stopped::Refused(e) => Panel::Stopped {
                action,
                why: why(&e, |key| self.say_in(key)),
                words: None,
            },
        });
    }

    /// The person confirms what the panel shows.
    pub(crate) fn confirm_undo(&mut self, tx: &mut Tx) {
        if let Some(Panel::Ask { action, seen, .. }) = self.undo.panel.take() {
            self.take_back(*action, &seen, tx);
        }
    }

    /// The person keeps the action the panel is about; the one before it is the last one now.
    pub(crate) fn skip_undo(&mut self) {
        if let Some(Panel::Stopped { action, .. }) = self.undo.panel.take() {
            self.undo.done.retain(|a| *a != *action);
        }
    }

    /// After a change of the document: the question shows what would happen now.
    pub(crate) fn reload_undo(&mut self) {
        let Some(Panel::Ask { action, seen, moved }) = &mut self.undo.panel else {
            return;
        };
        match self.host.preview(&Revert::Undo(action.clone())) {
            Ok(now) => {
                *moved |= !seen.still(&now);
                **seen = now;
            }
            Err(e) => {
                let a = (**action).clone();
                self.stopped(a, e);
            }
        }
    }
}

fn button(key: &str, words: &str, main: bool, look: Look, press: impl Fn(&mut Window, &mut Tx) + 'static) -> El {
    let mut b = Button::new(look.tr(words)).control_size(ControlSize::Small);
    if !main {
        b = b.variant(ButtonVariant::Ghost);
    }
    let b = b.on_press(move |s: &mut Window, tx: &mut Tx| press(s, tx));
    control(b.build(look.k), look).key(key)
}

fn reaction(s: &Window, r: &Reaction, look: Look) -> String {
    match r {
        Reaction::Seen => look.tr("react_seen"),
        Reaction::Working(note) if note.trim().is_empty() => look.tr("react_working"),
        Reaction::Working(note) => look.tf("react_working_note", &[("what", note.trim())]),
        Reaction::Finished => look.tr("react_finished"),
        Reaction::Replied(_) => look.tr("react_replied"),
        Reaction::Edited(block) => {
            let name = agent::name(&s.snap.document, block, s.media.on);
            look.tf("react_edited", &[("what", &name)])
        }
    }
}

/// The panel over the line of the agent. What it compares scrolls: the buttons are in view in a
/// window of any `height`.
pub(crate) fn panel(s: &Window, look: Look, height: f32) -> Option<El> {
    let p = s.undo.panel.as_ref()?;
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let line = |words: String, key: String| text(words).font(ty.small).color(k.c.text_base).wrap().key(key);
    let head = |words: String| {
        let t = text(words).font(ty.small_strong).color(k.c.text_strong);
        t.wrap().key("undo-title")
    };
    let c = col()
        .key("undo-panel")
        .w_full()
        .gap(space.lines)
        .px(space.page)
        .py(space.footer)
        .fill(k.c.bg_base)
        .border_sides([0.5, 0.0, 0.0, 0.0], k.c.border_weak);
    let list = || {
        col()
            .key("undo-body")
            .w_full()
            .gap(space.block)
            .max_h((height - 300.0).clamp(96.0, 420.0))
            .scroll(ScrollSpec::default())
    };
    let buttons = row().gap(space.inline).items_center();
    let close = |words| button("undo-close", words, false, look, |s, _| s.undo.panel = None);
    Some(match p {
        Panel::Note(words) => c.child(
            row()
                .w_full()
                .gap(space.inline)
                .items_center()
                .child(line(words.clone(), "undo-note".into()).grow(1.0).min_w(0.0))
                .child(close("undo_close")),
        ),
        Panel::Stopped { action, why, words } => {
            let mut c = c
                .child(head(s.action_at(action)))
                .child(line(look.tf("undo_stopped", &[("what", why)]), "undo-why".into()));
            if let Some(w) = words {
                let legend = line(look.tr("undo_compare"), "undo-legend".into()).color(k.c.text_muted);
                c = c.child(list().child(legend).children(parts(w, "undo-left", look)));
            }
            let skip = button("undo-skip", "undo_skip", false, look, |s, _| s.skip_undo());
            c.child(buttons.child(close("undo_close")).child(skip))
        }
        Panel::Ask { action, seen, moved } => {
            let mut c = c.child(head(look.tf("undo_title", &[("what", &s.action_at(action))])));
            if *moved {
                c = c.child(line(look.tr("undo_moved"), "undo-moved".into()).color(look.holds));
            }
            let mut body = list();
            if !seen.reactions.is_empty() {
                let one = |(n, r)| line(format!("• {}", reaction(s, r, look)), format!("undo-reaction-{n}"));
                body = body
                    .child(title("undo_reacted", look))
                    .children(seen.reactions.iter().enumerate().map(one));
            }
            body = body.child(title("undo_result", look));
            for t in &seen.blocks {
                let both = Comparison::of(Some(&t.now), Some(&t.then));
                body = body.children(parts(&both, &format!("undo-{}", t.block), look));
            }
            body = body.children(effects(s, seen, look));
            if !seen.kept.is_empty() {
                body = body.child(title("undo_kept", look));
                for x in &seen.kept {
                    let name = agent::name(&s.snap.document, &x.block, s.media.on);
                    let both = Comparison::of(x.was.as_ref(), x.now.as_ref());
                    body = body.child(line(name, format!("undo-kept-{}", x.block))).children(parts(
                        &both,
                        &format!("kept-{}", x.block),
                        look,
                    ));
                }
            }
            let yes = button("undo-yes", "undo_yes", true, look, Window::confirm_undo);
            c.child(body).child(buttons.child(yes).child(close("undo_no")))
        }
    })
}

/// On top of the page: the last write is there, its versions are not.
pub(crate) fn trouble(s: &Window, look: Look) -> Option<El> {
    let why = s.undo.unsaved.as_ref()?;
    let words = text(look.tf("history_unsaved", &[("what", why)]));
    let words = words.font(look.page.text.note).color(look.holds).wrap();
    Some(words.key("history-unsaved"))
}
