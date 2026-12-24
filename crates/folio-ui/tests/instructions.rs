//! Instructions in the window (SPEC §7), headless: the kind of what the person writes
//! (`editors`) and
//! did not send (`unsent`), the kind, the state and the reports of what they sent (`sent`), what remains at
//! Done (`left`), and a host that takes no instructions (`plain`).

mod common;
#[path = "instructions/editors.rs"]
mod editors;
#[path = "instructions/left.rs"]
mod left;
#[path = "instructions/plain.rs"]
mod plain;
#[path = "instructions/sent.rs"]
mod sent;
#[path = "instructions/unsent.rs"]
mod unsent;

use common::*;
use folio_core::{
    Attrs, Content, Document, InstructionState, Kind, MessageId, MessageKind, NewBlock, Op, Policy, Report,
    ReportOutcome, Tldr, apply,
};
use folio_ui::{Host, Lang, MemoryHost};
use rune::{Key, Mods};

/// Two text blocks and nothing that holds Done.
fn plan() -> Document {
    let block = |id: &str, words: &str| NewBlock {
        id: id.into(),
        section: None,
        heading: Some(id.into()),
        attrs: Attrs::default(),
        depends_on: vec![],
        content: Content::Text { text: words.into() },
    };
    let write = Op::agent(Kind::Write {
        tldr: Tldr::default(),
        blocks: vec![
            block("goal", "Notes open with no network."),
            block("steps", "Make a table."),
        ],
    });
    after(&Document::default(), [write])
}

fn after(d: &Document, ops: impl IntoIterator<Item = Op>) -> Document {
    ops.into_iter().fold(d.clone(), |d, op| {
        apply(&d, op, &Policy::standalone()).unwrap().document
    })
}

fn ask(block: &str, text: &str, kind: MessageKind) -> Op {
    Op::person(Kind::Ask {
        thread: None,
        block: block.into(),
        range: None,
        text: text.into(),
        kind,
    })
}

fn instruct(thread: u32, text: &str) -> Op {
    Op::person(Kind::Reply {
        thread: tid(thread),
        text: text.into(),
        kind: MessageKind::Instruction,
    })
}

fn set_kind(message: MessageId, kind: MessageKind) -> Op {
    Op::person(Kind::SetKind { message, kind })
}

fn report(message: MessageId, activation: u32, outcome: ReportOutcome, text: &str) -> Op {
    let text = text.into();
    Op::agent(Kind::Report {
        message,
        activation,
        report: Report { outcome, text },
    })
}

fn close(thread: u32) -> Op {
    Op::person(Kind::CloseThread { thread: tid(thread) })
}

fn mid(thread: u32, n: u32) -> MessageId {
    MessageId::new(tid(thread), n)
}

/// The window of a host that takes instructions.
fn with(doc: Document) -> Win {
    open(
        MemoryHost::new(doc, Policy::standalone()).with_instructions(),
        None,
        SIZE,
    )
}

/// A thread on `goal`: a question, an answer, and an instruction in each state; `closed`.
fn four_states() -> Document {
    let answer = Op::agent(Kind::Answer {
        thread: tid(1),
        to: None,
        text: "Yes.".into(),
    });
    after(
        &plan(),
        [
            ask("goal", "Trains too?", MessageKind::Question),
            answer,
            instruct(1, "Add trains."),
            instruct(1, "Add planes."),
            instruct(1, "Move the notes."),
            instruct(1, "Add boats."),
            report(mid(1, 4), 1, ReportOutcome::Completed, "Added planes."),
            report(mid(1, 5), 1, ReportOutcome::NotPerformed, "There is one place."),
            set_kind(mid(1, 6), MessageKind::Question),
            close(1),
        ],
    )
}

impl Win {
    fn shortcut(&mut self) {
        let mods = Mods {
            cmd: true,
            shift: true,
            ..Default::default()
        };
        self.key(Key::Command('i'), mods);
    }

    /// The words drawn in the element keyed `key`, or inside it.
    fn says(&self, key: &str) -> String {
        let els = self.rt.elements();
        let e = els.iter().find(|e| e.key.as_deref() == Some(key));
        let path = &e.unwrap_or_else(|| panic!("no element `{key}`")).path;
        let inside = format!("{path}/");
        let mine = els.iter().filter(|e| e.path == *path || e.path.starts_with(&inside));
        mine.filter_map(|e| e.text.clone()).collect::<Vec<_>>().join(" ")
    }

    fn keys(&self) -> Vec<String> {
        self.rt.elements().into_iter().filter_map(|e| e.key).collect()
    }

    fn speak(&mut self, lang: Lang) {
        self.rt.update(move |s, _| s.options.lang = lang);
        self.settle();
    }

    fn kinds(&self, thread: u32) -> Vec<Option<MessageKind>> {
        let d = self.host.document();
        d.thread(&tid(thread))
            .unwrap()
            .messages
            .iter()
            .map(|m| m.kind)
            .collect()
    }

    fn state(&self, id: &MessageId) -> Option<InstructionState> {
        let d = self.host.document();
        let t = d.thread(&id.thread).unwrap();
        t.messages.iter().find(|m| m.id == *id).unwrap().instruction_state()
    }

    /// Asks on the whole block, as «Спросить» does; the field has the focus.
    fn ask_on(&mut self, block: &'static str) {
        self.press(&format!("ask-{block}"));
        self.settle();
        assert_eq!(self.focused().as_deref(), Some("ask-field"));
    }
}
