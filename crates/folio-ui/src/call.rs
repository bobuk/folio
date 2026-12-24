//! Calling the agent back from the window (SPEC §5.1, §7): what the host can start, the
//! person's consent to it, and the run while it lives. The host does the work
//! ([`crate::Host::calling`]); one that offers nothing has no part of this in its window.

use std::path::PathBuf;

use folio_core::ThreadId;
use rune::{El, ScrollSpec, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::look::Look;
use crate::win::Window;

/// What the called agent may do, for the person to read before they allow it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Reads files of the folder.
    ReadFolder,
    /// Reads every file the person can read, also outside the folder.
    ReadAll,
    /// Changes files of the folder.
    EditFolder,
    /// Runs folio's commands, and commands that only read.
    Commands,
    /// Runs any command in a sandbox that writes in the folder and temporary folders alone.
    Sandbox,
    /// The program keeps these limits itself and says so; folio cannot check them. True: it may
    /// change files.
    Own(bool),
    /// Never touches what these rules name.
    Never(Vec<String>),
    /// Gets these variables over the usual ones, by name.
    Variables(Vec<String>),
}

/// The conditions of a call, as the person sees them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terms {
    /// The agent's name.
    pub agent: String,
    pub program: PathBuf,
    /// The file it leads to, when the program is a link.
    pub real: Option<PathBuf>,
    pub directory: PathBuf,
    pub actions: Vec<Action>,
    /// The host's own mark of these very conditions: consent is to it, not to the words.
    pub mark: String,
}

/// What the host can do when the person calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// No agent said that it opened the document.
    Unknown,
    /// The agent is known and cannot be started.
    Unfit(Unfit),
    Ready {
        terms: Terms,
        /// The person allowed these conditions before.
        agreed: bool,
        /// Its conversation can go on; false: only a new one can begin.
        conversation: bool,
    },
}

/// Why a known agent cannot be started. The words are the host's details.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unfit {
    Program(String),
    Directory(String),
    /// Its limits are unknown or cannot be kept.
    Limits(String),
}

/// The run the host started, while it lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Starting,
    /// The agent works through what waits.
    Working,
    /// Nothing waits; the host calls it again when something comes.
    Watching,
    Stopping,
}

/// Why the last run ended with work left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The program is not there.
    Program,
    /// It has to be signed in.
    Login,
    /// Its limit is used up.
    Quota,
    /// Its conversation is not there any more.
    Conversation,
    /// It did not keep, or does not know, the limits it was given.
    Limits,
    /// The conditions are not those the person allowed.
    Changed,
    /// It ended and left questions or choices as they were.
    Unanswered,
    /// The run was cut off.
    Lost,
    /// Anything else, with the exit code when there is one.
    Other(Option<i32>),
}

/// Everything the window shows about a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calling {
    pub offer: Offer,
    pub run: Option<Run>,
    /// Of the last run, until another one starts.
    pub failure: Option<Failure>,
}

/// The person calls the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// The conditions the person saw.
    pub terms: Terms,
    /// They allowed them now; false: they did before.
    pub agrees: bool,
    /// They want a new conversation, since the old one is not there.
    pub new_conversation: bool,
}

/// Why nothing was started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    /// The conditions or the conversation are not what the person saw: show them again.
    Changed,
    /// An agent answers already, or nobody has to be called.
    Answering,
    Unfit(Unfit),
    Failed(Failure),
    Other(String),
}

/// What the person is asked, over the line of the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Panel {
    /// To allow these conditions.
    Terms(Terms),
    /// To begin a new conversation on conditions they allow, now (`agrees`) or before.
    New {
        terms: Terms,
        agrees: bool,
    },
    /// Nothing can be started: how to bind the document, or why not.
    Unknown,
    Unfit(Unfit),
}

impl Window {
    /// The host's word about calling now; `None` when it calls nobody.
    pub fn calling(&self) -> Option<&Calling> {
        self.calling.as_ref()
    }

    /// The run that lives now.
    pub(crate) fn run(&self) -> Option<Run> {
        self.calling()?.run
    }

    /// The person may call the agent: it is silent or stopped, and the host can call.
    pub(crate) fn may_call(&self) -> bool {
        self.calling().is_some_and(|c| c.run.is_none()) && self.agent_line().is_some_and(|l| l.needs_person())
    }

    /// «Позвать агента»: at once when the person allowed these conditions before, else it asks.
    pub fn call_agent(&mut self) {
        self.reread_calling();
        if !self.may_call() {
            return;
        }
        match self.calling.as_ref().map(|c| c.offer.clone()) {
            Some(Offer::Unknown) => self.panel = Some(Panel::Unknown),
            Some(Offer::Unfit(why)) => self.panel = Some(Panel::Unfit(why)),
            Some(Offer::Ready {
                terms, agreed: false, ..
            }) => self.panel = Some(Panel::Terms(terms)),
            Some(Offer::Ready {
                terms,
                conversation: false,
                ..
            }) => self.panel = Some(Panel::New { terms, agrees: false }),
            Some(Offer::Ready { terms, .. }) => self.start_call(terms, false, false),
            None => {}
        }
    }

    /// The person allows what the open panel says.
    pub fn agree_call(&mut self) {
        let there = matches!(
            self.calling.as_ref().map(|c| &c.offer),
            Some(Offer::Ready { conversation: true, .. })
        );
        match self.panel.take() {
            Some(Panel::Terms(terms)) if there => self.start_call(terms, true, false),
            // A new conversation is a question of its own.
            Some(Panel::Terms(terms)) => self.panel = Some(Panel::New { terms, agrees: true }),
            Some(Panel::New { terms, agrees }) => self.start_call(terms, agrees, true),
            other => self.panel = other,
        }
    }

    /// The person does not allow it, or closes the words: nothing starts.
    pub fn close_call(&mut self) {
        self.panel = None;
    }

    /// Ends the run the host started, and only it.
    pub fn stop_agent(&mut self) {
        if let Err(why) = self.host.stop_agent() {
            self.call_error = Some(why);
        }
        self.reload();
    }

    fn start_call(&mut self, terms: Terms, agrees: bool, new_conversation: bool) {
        self.panel = None;
        self.call_error = None;
        let call = Call {
            terms,
            agrees,
            new_conversation,
        };
        let out = self.host.call_agent(&call);
        self.reload();
        match out {
            Ok(()) | Err(CallError::Answering) => {}
            // Asks again with what is true now.
            Err(CallError::Changed) => {
                if let Some(Offer::Ready { terms, agreed, .. }) = self.calling.as_ref().map(|c| c.offer.clone()) {
                    self.panel = Some(match agreed {
                        true => Panel::New { terms, agrees: false },
                        false => Panel::Terms(terms),
                    });
                }
            }
            Err(CallError::Unfit(why)) => self.panel = Some(Panel::Unfit(why)),
            Err(CallError::Failed(f)) => {
                if let Some(c) = &mut self.calling {
                    c.failure = Some(f);
                }
            }
            Err(CallError::Other(why)) => self.call_error = Some(why),
        }
    }

    /// Asks the host again: a run may end with no change of the document. True when it differs.
    pub(crate) fn reread_calling(&mut self) -> bool {
        let now = self.host.calling();
        let moved = now != self.calling;
        if now.as_ref().is_none_or(|c| c.run.is_some()) {
            self.panel = None;
        }
        self.calling = now;
        moved
    }
}

/// The words of the line while a run lives.
pub(crate) fn run_words(r: Run, look: Look) -> String {
    look.tr(match r {
        Run::Starting => "call_starting",
        Run::Working => "call_working",
        Run::Watching => "call_watching",
        Run::Stopping => "call_stopping",
    })
}

/// Why the last run ended, with what the person can do about it.
pub(crate) fn failure_words(s: &Window, look: Look) -> Option<String> {
    if let Some(why) = &s.call_error {
        return Some(look.tf("fail_other", &[("what", why)]));
    }
    let c = s.calling()?;
    let (program, name) = match &c.offer {
        Offer::Ready { terms, .. } => (terms.program.display().to_string(), terms.agent.clone()),
        Offer::Unfit(Unfit::Program(what)) => (what.clone(), look.tr("agent")),
        _ => ("?".into(), look.tr("agent")),
    };
    Some(match c.failure? {
        Failure::Program => look.tf("fail_program", &[("what", &program)]),
        Failure::Login => look.tf("fail_login", &[("agent", &name), ("what", &program)]),
        Failure::Quota => look.tf("fail_quota", &[("agent", &name)]),
        Failure::Conversation => look.tr("fail_conversation"),
        Failure::Limits => look.tr("fail_limits"),
        Failure::Changed => look.tr("fail_changed"),
        Failure::Unanswered => look.tr("fail_unanswered"),
        Failure::Lost => look.tr("fail_lost"),
        Failure::Other(code) => {
            let code = code.map_or_else(|| "?".into(), |c| c.to_string());
            look.tf("fail_code", &[("n", &code)])
        }
    })
}

/// «Позвать агента», where it can be pressed: on the line and at a question that waits.
pub(crate) fn button(s: &Window, key: String, look: Look) -> Option<El> {
    if !s.may_call() {
        return None;
    }
    let again = s.calling().is_some_and(|c| c.failure.is_some());
    Some(small(
        look.tr(if again { "call_again" } else { "call_agent" }),
        key,
        look,
        |s| s.call_agent(),
    ))
}

/// The button at a thread that waits for the agent.
pub(crate) fn at_thread(s: &Window, t: &ThreadId, look: Look) -> Option<El> {
    Some(
        row()
            .key(format!("call-row-{t}"))
            .child(button(s, format!("call-{t}"), look)?),
    )
}

pub(crate) fn stop_button(look: Look) -> El {
    small(look.tr("call_stop"), "call-stop".into(), look, |s| s.stop_agent())
}

pub(crate) fn small(label: String, key: String, look: Look, press: impl Fn(&mut Window) + 'static) -> El {
    Button::new(label)
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut Window| press(s))
        .build(look.k)
        .key(key)
}

fn action_words(a: &Action, look: Look) -> String {
    let list = |l: &[String]| l.join(", ");
    match a {
        Action::ReadFolder => look.tr("may_read_folder"),
        Action::ReadAll => look.tr("may_read_all"),
        Action::EditFolder => look.tr("may_edit_folder"),
        Action::Commands => look.tr("may_commands"),
        Action::Sandbox => look.tr("may_sandbox"),
        Action::Own(false) => look.tr("may_own_read"),
        Action::Own(true) => look.tr("may_own_edit"),
        Action::Never(rules) => look.tf("may_never", &[("what", &list(rules))]),
        Action::Variables(names) => look.tf("may_variables", &[("what", &list(names))]),
    }
}

/// What the person is asked before anything starts, above the line of the agent. A long list of
/// rules scrolls: the warning and the buttons are in view in a window of any `height`.
pub(crate) fn panel(s: &Window, look: Look, height: f32) -> Option<El> {
    let p = s.panel.as_ref()?;
    let k = look.k;
    let (ty, space) = (&look.page.text, &look.page.space);
    let title = |key| {
        text(look.tr(key))
            .font(ty.small_strong)
            .color(k.c.text_strong)
            .wrap()
            .key("call-title")
    };
    let line = |words: String, key: String| text(words).font(ty.small).color(k.c.text_base).wrap().key(key);
    let mut c = col()
        .key("call-panel")
        .w_full()
        .gap(space.lines)
        .px(space.page)
        .py(space.footer)
        .fill(k.c.bg_base)
        .border_sides([0.5, 0.0, 0.0, 0.0], k.c.border_weak);
    let mut buttons = row().gap(space.inline).items_center();
    let conditions = |c: El, t: &Terms| {
        let mut list = col()
            .key("call-terms")
            .w_full()
            .gap(space.lines)
            .max_h((height - 330.0).max(72.0))
            .scroll(ScrollSpec::default());
        let mut program = t.program.display().to_string();
        if let Some(real) = &t.real {
            program = format!("{program} → {}", real.display());
        }
        list = list
            .child(line(
                look.tf("call_program", &[("agent", &t.agent), ("what", &program)]),
                "call-program".into(),
            ))
            .child(line(
                look.tf("call_folder", &[("what", &t.directory.display().to_string())]),
                "call-folder".into(),
            ))
            .child(line(look.tr("call_may"), "call-may".into()));
        for (i, a) in t.actions.iter().enumerate() {
            list = list.child(line(format!("• {}", action_words(a, look)), format!("call-action-{i}")));
        }
        c.child(list).child(
            text(look.tf("call_secrets", &[("agent", &t.agent)]))
                .font(ty.small)
                .color(look.holds)
                .wrap()
                .key("call-secrets"),
        )
    };
    match p {
        Panel::Terms(t) => {
            c = conditions(c.child(title("call_title")), t).child(line(look.tr("call_remember"), "call-note".into()));
            buttons = buttons
                .child(small(look.tr("call_allow"), "call-allow".into(), look, |s| {
                    s.agree_call()
                }))
                .child(small(look.tr("call_deny"), "call-close".into(), look, |s| {
                    s.close_call()
                }));
        }
        Panel::New { terms, .. } => {
            c = conditions(
                c.child(title("call_new_title"))
                    .child(line(look.tr("call_new_note"), "call-note".into())),
                terms,
            );
            buttons = buttons
                .child(small(look.tr("call_new"), "call-new".into(), look, |s| s.agree_call()))
                .child(small(look.tr("call_deny"), "call-close".into(), look, |s| {
                    s.close_call()
                }));
        }
        Panel::Unknown | Panel::Unfit(_) => {
            let path = s.path().map(|p| p.display().to_string()).unwrap_or_default();
            let why = match p {
                Panel::Unfit(Unfit::Program(what)) => look.tf("fail_program", &[("what", what)]),
                Panel::Unfit(Unfit::Directory(what)) => look.tf("unfit_folder", &[("what", what)]),
                Panel::Unfit(Unfit::Limits(what)) => look.tf("unfit_limits", &[("what", what)]),
                _ => look.tf("call_unknown", &[("file", &path)]),
            };
            c = c
                .child(title("call_cannot"))
                .child(line(why, "call-why".into()))
                .child(line(look.tr("call_by_hand"), "call-note".into()));
            let copy = if s.copied { "copied" } else { "copy_request" };
            buttons = buttons
                .child(
                    Button::new(look.tr(copy))
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Small)
                        .on_press(|s: &mut Window, tx: &mut Tx| s.copy_request(tx))
                        .build(k)
                        .key("call-copy"),
                )
                .child(small(look.tr("call_close"), "call-close".into(), look, |s| {
                    s.close_call()
                }));
        }
    }
    Some(c.child(buttons))
}
