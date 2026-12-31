//! Instructions of the person in the window (SPEC §7), where the host takes them
//! ([`crate::Host::instructions`]): the kind of a message being written, the kind and the state
//! of a sent one with the agent's reports, and how many remain. ⌘⇧I changes the kind of the
//! field being typed in, or of the selected message, and of nothing else.

use std::collections::btree_map::Entry;

use folio_core::{Activation, Author, Document, InstructionState, Kind, Message, MessageId, MessageKind, Thread};
use folio_core::{ReportOutcome, ThreadId};
use rune::{El, KeyEvent, col, row};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::look::Look;
use crate::say::text;
use crate::search::{self, Field};
use crate::status;
use crate::texts::{self, Lang};
use crate::threads;
use crate::win::Window;

/// ⌘⇧I (Ctrl+Shift+I off macOS).
pub fn is_shortcut(key: &KeyEvent) -> bool {
    key.is_command('i') && key.mods.shift && !key.mods.alt
}

fn other(kind: MessageKind) -> MessageKind {
    match kind {
        MessageKind::Question => MessageKind::Instruction,
        MessageKind::Instruction => MessageKind::Question,
    }
}

impl Window {
    /// The host takes instructions ([`crate::Host::instructions`]).
    pub fn instructions(&self) -> bool {
        self.instructions
    }

    /// The kind of the message being written: the question, or the reply to a thread.
    pub fn kind_of_field(&self, thread: Option<&ThreadId>) -> MessageKind {
        match thread {
            None => self.composer.as_ref().map(|c| c.kind),
            Some(t) => self.reply_kinds.get(t).copied(),
        }
        .unwrap_or_default()
    }

    /// The other kind for the message being written; its words and the focus stay. False when
    /// the host takes no instructions.
    pub fn toggle_field(&mut self, thread: Option<&ThreadId>) -> bool {
        if !self.instructions {
            return false;
        }
        match thread {
            None => {
                if let Some(c) = &mut self.composer {
                    c.kind = other(c.kind);
                }
            }
            Some(t) => match self.reply_kinds.entry(t.clone()) {
                Entry::Occupied(e) => {
                    e.remove();
                }
                Entry::Vacant(e) => {
                    e.insert(MessageKind::Instruction);
                }
            },
        }
        true
    }

    /// ⌘⇧I in the field of a message. Its handler sees the key before the field, which takes
    /// ⌘I for itself.
    pub(crate) fn field_shortcut(&mut self, thread: Option<&ThreadId>, key: &KeyEvent) -> bool {
        is_shortcut(key) && self.toggle_field(thread)
    }

    /// The other kind for a sent message of the person. One with no kind becomes an
    /// instruction. False when it cannot change.
    pub fn toggle_message(&mut self, id: &MessageId) -> bool {
        if !self.instructions || self.snap.document.done() {
            return false;
        }
        let mut all = self.snap.document.threads.iter().flat_map(|t| &t.messages);
        let Some(m) = all.find(|m| m.id == *id && m.author == Author::Person) else {
            return false;
        };
        let kind = other(m.kind.unwrap_or_default());
        let message = id.clone();
        self.op(Kind::SetKind { message, kind }, None);
        true
    }
}

/// The kind of the message being written; a press changes it. The field keeps the focus.
pub fn field_kind(s: &Window, thread: Option<&ThreadId>, look: Look) -> Option<El> {
    if !s.instructions() {
        return None;
    }
    let key = match thread {
        None => "ask-kind".to_owned(),
        Some(t) => format!("reply-kind-{t}"),
    };
    let words = look.tr(match s.kind_of_field(thread) {
        MessageKind::Question => "kind_question",
        MessageKind::Instruction => "kind_instruction",
    });
    let thread = thread.cloned();
    let mut b = Button::new(format!("{words} ⌘⇧I"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small);
    if s.kind_of_field(thread.as_ref()) == MessageKind::Instruction {
        b = b.variant(ButtonVariant::Neutral);
    }
    Some(
        b.on_press(move |s: &mut Window| {
            s.toggle_field(thread.as_ref());
        })
        .build(look.k)
        .key(key)
        .help(look.tr("kind_help"))
        .keeps_text_selection(),
    )
}

/// A sent message of the person, `words`, with its kind, its state, what the agent does about
/// it and reported, and the button of the other kind. A press on the message or Tab selects it
/// for ⌘⇧I.
pub fn sent(s: &Window, m: &Message, inherited: bool, words: El, look: Look) -> El {
    let k = look.k;
    let space = &look.page.space;
    let done = s.snap.document.done();
    let open = m.open_instruction();
    let works = open && !done && {
        let live = status::live_on(&m.id, &s.snap.agent, s.opened, s.now);
        matches!(live, status::Live::Answering(_))
    };
    let pen = works.then(|| s.motion.pen(&format!("pen-{}", m.id), look));
    let mut line = row().w_full().gap(space.inline).items_center().children(pen).child(
        text(state_words(s, m, inherited, look))
            .font(look.page.text.note)
            .color(if open || inherited { look.holds } else { k.c.text_muted })
            .wrap()
            .shrink()
            .key(format!("state-{}", m.id)),
    );
    if !done {
        let to = if m.kind == Some(MessageKind::Instruction) {
            "make_question"
        } else {
            "make_instruction"
        };
        let id = m.id.clone();
        line = line.child(
            Button::new(look.tr(to))
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut Window| {
                    s.toggle_message(&id);
                })
                .build(k)
                .key(format!("kind-{}", m.id))
                .help(format!("{} ⌘⇧I", look.tr("kind_help")))
                .keeps_text_selection(),
        );
    }
    let mut c = col()
        .key(format!("sent-{}", m.id))
        .w_full()
        .gap(space.tight)
        .child(words)
        .child(line);
    for (i, a) in m.activations.iter().enumerate() {
        c = c.children(report(s, m, i + 1, a, look));
    }
    if done {
        return c;
    }
    let id = m.id.clone();
    c.radius(4.0)
        .focusable(true)
        .focus_ring(1.0, 2.0, look.accent)
        .focus_ring_always()
        .on_key(move |s: &mut Window, key, _| is_shortcut(key) && s.toggle_message(&id))
}

/// «Инструкция · открыта · в очереди».
fn state_words(s: &Window, m: &Message, inherited: bool, look: Look) -> String {
    let kind = match m.kind {
        Some(MessageKind::Question) => "kind_question",
        Some(MessageKind::Instruction) => "kind_instruction",
        None => "kind_none",
    };
    let mut parts = vec![look.tr(kind)];
    parts.extend(m.instruction_state().map(|st| look.tr(state_key(st))));
    if inherited {
        parts.push(look.tr("state_inherited"));
    }
    if m.open_instruction() && !s.snap.document.done() {
        let live = status::live_on(&m.id, &s.snap.agent, s.opened, s.now);
        parts.push(threads::live_words(live, "agent_working", look));
    }
    parts.join(" · ")
}

fn state_key(state: InstructionState) -> &'static str {
    match state {
        InstructionState::Open => "state_open",
        InstructionState::Completed => "state_completed",
        InstructionState::NotPerformed => "state_not_performed",
        InstructionState::Withdrawn => "state_withdrawn",
    }
}

/// How activation `n` ended; an earlier one says its number too.
pub(crate) fn report_name(m: &Message, n: usize, lang: Lang) -> Option<String> {
    let ended = m.activations.get(n - 1)?.report.as_ref().map(|r| match r.outcome {
        ReportOutcome::Completed => "report_completed",
        ReportOutcome::NotPerformed => "report_not_performed",
    });
    if n < m.activations.len() {
        let what = texts::t(lang, ended.unwrap_or("state_withdrawn"));
        return Some(texts::tf(lang, "earlier", &[("n", &n.to_string()), ("what", what)]));
    }
    ended.map(|key| texts::t(lang, key).to_owned())
}

/// What the agent reported on activation `n`.
fn report(s: &Window, m: &Message, n: usize, a: &Activation, look: Look) -> Option<El> {
    let (key, who) = (format!("report-{}-{n}", m.id), report_name(m, n, look.lang)?);
    Some(match &a.report {
        Some(r) => {
            let marks = search::marks(s, &Field::Report(m.id.clone(), n));
            threads::message(key, &who, &r.text, marks, None, look)
        }
        None => text(who).font(look.page.text.small).color(look.k.c.text_base).key(key),
    })
}

/// The instructions that remain, on a folded closed thread; none, no words.
pub fn folded(t: &Thread, look: Look) -> Option<El> {
    let n = t.open_instructions().count();
    (n > 0).then(|| {
        count("folded_open", n, look)
            .font(look.page.text.note)
            .key(format!("open-{}", t.id))
    })
}

/// How many instructions remain in the whole document, before Done; and how many messages with
/// no kind may ask for work. None of them holds Done, and no words say that there are none.
pub fn left(s: &Window, look: Look) -> Vec<El> {
    if !s.instructions() {
        return Vec::new();
    }
    let d: &Document = &s.snap.document;
    let old: usize = d.threads.iter().map(|t| t.inherited().count()).sum();
    let open = d.open_instructions().count();
    let all = [
        ("instructions_left", "instructions-left", open),
        ("inherited_left", "inherited-left", old),
    ];
    let some = all.into_iter().filter(|(.., n)| *n > 0);
    some.map(|(words, key, n)| count(words, n, look).shrink().key(key))
        .collect()
}

pub(crate) fn count(key: &str, n: usize, look: Look) -> El {
    let color = if n > 0 { look.holds } else { look.k.c.text_muted };
    text(look.tf(key, &[("n", &n.to_string())]))
        .font(look.page.text.small)
        .color(color)
        .wrap()
}
