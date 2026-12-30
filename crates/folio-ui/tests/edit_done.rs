//! A done document the person changes in the window (SPEC §7), over a host that saves the
//! document and its history in one step and reads both back for every snapshot, as an embedding
//! app does: by the keys and presses of the person, at Done and a year later.

mod common;
#[path = "edit_done/completion.rs"]
mod completion;

use std::sync::{Arc, Mutex};

use common::*;
use folio_core::{
    Anchor, Author, Block, Changes, Content, Decision, DecisionOption, Document, DoneEdit, DoneHistory, DoneOp, Error,
    Kind, Message, MessageId, MessageKind, Op, Policy, Thread, ThreadState, apply,
};
use folio_ui::{CompletionDesk, Host, MemoryHost, Notify, Options, Snapshot, Window};
use rstest::rstest;
use rune::{App, Env, Key};

const LETS: Policy = Policy::standalone().with_done_edits();
const DONE_AT: i64 = 1_800_000_000;
const ONE: &str = "The blue kettle holds seven cups.";
const TWO: &str = "Green leaves stay in a tin.";

type Clock = fn() -> i64;

fn at_done() -> i64 {
    DONE_AT
}

fn a_year_later() -> i64 {
    DONE_AT + 365 * 24 * 3600
}

/// What the host saved last, as text: only this is there after a reload.
struct Disk {
    document: String,
    history: String,
    /// Why nothing can be saved now.
    broken: Option<String>,
    saves: usize,
    watchers: Vec<Notify>,
}

#[derive(Clone)]
struct SavingHost {
    disk: Arc<Mutex<Disk>>,
    policy: Policy,
    panels: Option<Arc<completion::Panels>>,
}

impl SavingHost {
    fn new(doc: &Document, policy: Policy) -> SavingHost {
        let disk = Disk {
            document: serde_json::to_string(doc).unwrap(),
            history: "null".into(),
            broken: None,
            saves: 0,
            watchers: Vec::new(),
        };
        SavingHost {
            disk: Arc::new(Mutex::new(disk)),
            policy,
            panels: None,
        }
    }

    fn document(&self) -> Document {
        serde_json::from_str(&self.disk.lock().unwrap().document).unwrap()
    }

    fn edits(&self) -> Vec<DoneEdit> {
        self.done_history().map(|h| h.edits).unwrap_or_default()
    }

    fn saves(&self) -> usize {
        self.disk.lock().unwrap().saves
    }

    fn breaks(&self, why: Option<&str>) {
        self.disk.lock().unwrap().broken = why.map(str::to_owned);
    }

    fn text(&self, block: &str) -> String {
        self.document().block(block).unwrap().text()
    }
}

impl Host for SavingHost {
    fn snapshot(&self) -> Snapshot {
        let document = self.document();
        Snapshot {
            readiness: document.readiness(&self.policy),
            document,
            ..Snapshot::default()
        }
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        let before = self.document();
        let c = apply(&before, op, &self.policy)?;
        if c.noop {
            return Ok(c);
        }
        let history = DoneHistory::after(self.done_history().as_ref(), &before, &c);
        let watchers = {
            let mut d = self.disk.lock().unwrap();
            if let Some(why) = &d.broken {
                return Err(Error::Refused {
                    rule: "save",
                    message: why.clone(),
                });
            }
            d.document = serde_json::to_string(&c.document).unwrap();
            d.history = serde_json::to_string(&history).unwrap();
            d.saves += 1;
            d.watchers.clone()
        };
        watchers.iter().for_each(|w| w());
        Ok(c)
    }

    fn watch(&self, notify: Notify) {
        self.disk.lock().unwrap().watchers.push(notify);
    }

    fn edits_done(&self) -> bool {
        self.policy.person_edits_done
    }

    fn done_history(&self) -> Option<DoneHistory> {
        serde_json::from_str(&self.disk.lock().unwrap().history).unwrap()
    }

    fn completion(&self) -> Option<Arc<dyn CompletionDesk>> {
        self.panels.clone().map(|p| p as Arc<dyn CompletionDesk>)
    }
}

fn cups() -> Block {
    let option = |label: &str, text: &str| DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    };
    Block {
        content: Content::Decision(Decision {
            question: "Which cups?".into(),
            options: vec![option("a", "Glass"), option("b", "Clay")],
            chosen: Some(0),
            own: None,
            recommended: Some(0),
            reason: String::new(),
            decided_by: Author::Agent,
            confirmed_at: None,
            waits: None,
            product: false,
        }),
        ..text_block("cups", "")
    }
}

/// Two text blocks, a decision, and an answered question on the second block.
fn open_doc() -> Document {
    let message = |n, author, text: &str| Message {
        id: MessageId::new(tid(1), n),
        author,
        text: text.into(),
        in_reply_to: (n == 2).then(|| MessageId::new(tid(1), 1)),
        kind: (n == 1).then_some(MessageKind::Question),
        activations: vec![],
        selected: None,
    };
    Document {
        blocks: vec![text_block("one", ONE), text_block("two", TWO), cups()],
        threads: vec![Thread {
            id: tid(1),
            anchor: Anchor::capture("two", TWO, 0, 5).unwrap(),
            state: ThreadState::Open,
            messages: vec![
                message(1, Author::Person, "Which leaves?"),
                message(2, Author::Agent, "Sencha."),
            ],
            suggestions: vec![],
        }],
        ..Document::default()
    }
}

/// The document finished by the person, or by itself.
fn done_doc(by: Author) -> Document {
    let kind = Kind::Done { at: DONE_AT };
    apply(&open_doc(), Op { by, kind }, &Policy::standalone())
        .unwrap()
        .document
}

/// A window over `host` that closes once the document is done, as a review's.
fn review(host: impl Host, clock: Clock) -> Win {
    let options = Options {
        close_on_done: true,
        ..Options::default()
    };
    let mut rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(host, options, clock))
        .headless_runtime((980.0, 1400.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let inner = MemoryHost::new(Document::default(), Policy::standalone());
    let mut w = Win {
        rt,
        host: inner,
        t: 0.0,
    };
    w.settle();
    w
}

fn closes(w: &mut Win) -> bool {
    w.rt.take_shell_request() == Some(rune::Shell::Close)
}

/// Types `words` over what the field with the focus holds, and sends them.
fn send(w: &mut Win, words: &str) {
    w.cmd(Key::Command('a'));
    w.type_text(words);
    w.cmd(Key::Enter);
}

fn edit_one(w: &mut Win, words: &str) {
    w.double_press("md-one");
    send(w, words);
}

/// The five changes, each as the person makes it.
fn all_five(w: &mut Win) {
    edit_one(w, "The red kettle holds six cups.");
    w.press("opt-cups-1");
    w.press("own-cups");
    send(w, "Tin mugs");
    w.select("md-two/b0", 6..12);
    w.comment();
    send(w, "Whose leaves?");
    w.click("reply-t0001");
    send(w, "From where?");
}

#[rstest]
fn the_window_changes_a_done_document_saves_each_change_and_stays(
    #[values(at_done, a_year_later)] clock: Clock,
    #[values(Author::Person, Author::Daemon)] by: Author,
) {
    let was = done_doc(by);
    let host = SavingHost::new(&was, LETS);
    let mut w = review(host.clone(), clock);
    assert!(!closes(&mut w), "it closed because the document was done");
    all_five(&mut w);
    assert!(!closes(&mut w), "it closed after a change");
    assert_eq!(w.rt.state.error, None);

    let now = host.document();
    assert_eq!((now.done(), now.meta.done_at), (true, Some(DONE_AT)));
    assert_eq!(host.saves(), 5);
    let history = host.done_history().unwrap();
    assert_eq!(history.outcome, was.outcome());
    let got: Vec<_> = history
        .edits
        .iter()
        .map(|e| {
            let message = e.message.as_ref().map(ToString::to_string);
            (
                e.revision - was.revision,
                e.op,
                e.block.as_str(),
                message,
                e.old.as_deref(),
                e.new.as_str(),
            )
        })
        .collect();
    let id = |s: &str| Some(s.to_owned());
    let want = [
        (
            1,
            DoneOp::Edit,
            "one",
            None,
            Some(ONE),
            "The red kettle holds six cups.",
        ),
        (2, DoneOp::Pick, "cups", None, Some("Glass"), "Clay"),
        (3, DoneOp::Own, "cups", None, Some("Clay"), "Tin mugs"),
        (4, DoneOp::Ask, "two", id("t0002.1"), None, "Whose leaves?"),
        (5, DoneOp::Reply, "two", id("t0001.3"), None, "From where?"),
    ];
    assert_eq!(got, want);

    // Another window reads what was saved, and goes on from it.
    drop(w);
    let mut w = review(host.clone(), clock);
    assert!(w.words("block-one").contains("red kettle"));
    assert_eq!(
        w.rt.state.done_history(),
        Some(history.clone()),
        "the host's own parts see it"
    );
    edit_one(&mut w, "No kettle.");
    let again = host.done_history().unwrap();
    assert_eq!(
        (&again.outcome, &again.edits[..5]),
        (&history.outcome, &history.edits[..])
    );
    assert_eq!(again.edits[5].old.as_deref(), Some("The red kettle holds six cups."));
}

#[test]
fn the_footer_says_done_and_offers_no_way_back() {
    let host = SavingHost::new(&done_doc(Author::Person), LETS);
    let mut w = review(host.clone(), at_done);
    assert!(!w.has("reopen") && !w.has("done"));
    let footer = w.words("footer");
    assert_eq!(footer, text_of("done"));
    w.click("reply-t0001");
    send(&mut w, "From where?");
    assert_eq!(w.words("footer"), footer, "a change alters the footer");
    assert!(
        !w.has("live-t0001"),
        "a question waits for an agent that writes nothing here"
    );
    w.cmd(Key::Command('d'));
    assert_eq!(host.saves(), 1, "⌘D did something");
}

#[test]
fn done_in_the_window_still_ends_its_review() {
    let host = SavingHost::new(&open_doc(), LETS);
    let mut w = review(host.clone(), at_done);
    edit_one(&mut w, "Before Done.");
    assert!(w.has("done") && !closes(&mut w));
    w.cmd(Key::Command('d'));
    w.settle();
    assert!(host.document().done() && closes(&mut w));
    let history = host.done_history().unwrap();
    assert_eq!(
        (history.outcome.blocks[0].text.as_str(), history.edits.len()),
        ("Before Done.", 0)
    );
}

/// Without the permission the window of a done document is for reading, and has the way back.
#[test]
fn a_host_that_says_nothing_has_the_window_and_the_refusals_as_before() {
    let was = done_doc(Author::Person);
    let host = SavingHost::new(&was, Policy::standalone());
    let mut w = review(host.clone(), a_year_later);
    assert!(!closes(&mut w) && w.has("reopen"));
    all_five(&mut w);
    assert_eq!((host.saves(), host.document()), (0, was));
    assert_eq!(host.done_history(), None);
    w.press("reopen");
    assert!(!host.document().done(), "the way back is gone");
}

/// A window that shows the permission does not give it: the host's policy decides.
#[test]
fn the_window_alone_gives_no_permission_and_the_agent_has_none() {
    struct Says(SavingHost);
    impl Host for Says {
        fn snapshot(&self) -> Snapshot {
            self.0.snapshot()
        }
        fn apply(&self, op: Op) -> Result<Changes, Error> {
            self.0.apply(op)
        }
        fn watch(&self, notify: Notify) {
            self.0.watch(notify);
        }
        fn edits_done(&self) -> bool {
            true
        }
    }
    let was = done_doc(Author::Person);
    let host = SavingHost::new(&was, Policy::standalone());
    let mut w = review(Says(host.clone()), at_done);
    edit_one(&mut w, "Mine.");
    assert!(w.has("edit-error"), "the refusal does not show");
    assert_eq!(host.document(), was);

    let host = SavingHost::new(&was, LETS);
    let answer = Kind::Answer {
        thread: tid(1),
        to: None,
        text: "All.".into(),
    };
    assert_eq!(host.apply(Op::agent(answer)).unwrap_err().rule(), "done");
    assert_eq!((host.saves(), host.edits()), (0, vec![]));
}

#[test]
fn a_save_on_an_old_version_records_nothing_until_the_person_saves_over_it() {
    let host = SavingHost::new(&done_doc(Author::Person), LETS);
    let mut w = review(host.clone(), at_done);
    w.double_press("md-one");
    // Another window of the person saves the same block first.
    let mut other = review(host.clone(), at_done);
    edit_one(&mut other, "From the other window.");
    w.settle();
    send(&mut w, "From this one.");
    assert_eq!(
        (host.edits().len(), host.text("one").as_str()),
        (1, "From the other window.")
    );
    let field = w.rt.state.editor.as_ref().expect("the words are gone");
    assert_eq!(field.edit.text, "From this one.");
    w.press("edit-save");
    let edits = host.edits();
    assert_eq!(edits.len(), 2);
    assert_eq!(edits[1].old.as_deref(), Some("From the other window."));
}

#[test]
fn a_failed_save_changes_nothing_and_keeps_the_words_to_save_again() {
    let was = done_doc(Author::Person);
    let host = SavingHost::new(&was, LETS);
    let mut w = review(host.clone(), at_done);
    host.breaks(Some("the disk is full"));
    edit_one(&mut w, "Mine.");
    assert!(w.words("edit-error").contains("the disk is full"));
    assert_eq!((host.document(), host.done_history()), (was, None));
    assert!(w.has("edit-field") && !closes(&mut w));
    host.breaks(None);
    w.press("edit-save");
    assert!(!w.has("edit-field"));
    assert_eq!((host.edits().len(), host.text("one").as_str()), (1, "Mine."));
}

#[test]
fn the_same_words_and_the_same_choice_save_nothing() {
    let host = SavingHost::new(&done_doc(Author::Person), LETS);
    let mut w = review(host.clone(), at_done);
    w.double_press("md-one");
    w.press("edit-save");
    assert!(!w.has("edit-field"), "the field stayed open");
    w.press("opt-cups-0");
    w.click("reply-t0001");
    w.cmd(Key::Enter);
    assert_eq!((host.saves(), host.edits()), (0, vec![]));
}

#[test]
fn cmd_z_in_a_field_takes_back_the_typing_alone() {
    let host = SavingHost::new(&done_doc(Author::Person), LETS);
    let mut w = review(host.clone(), at_done);
    w.double_press("md-one");
    w.cmd(Key::Command('a'));
    w.type_text("Not this.");
    w.cmd(Key::Command('z'));
    assert_eq!(w.rt.state.editor.as_ref().unwrap().edit.text, ONE);
    assert_eq!(host.saves(), 0);
    send(&mut w, "This.");
    assert_eq!((host.edits().len(), host.text("one").as_str()), (1, "This."));
}

/// The window's own list of actions has what was done before Done; a change after it is in the
/// document's history.
#[test]
fn cmd_z_in_the_window_does_not_take_back_a_change_of_a_done_document() {
    let host = MemoryHost::new(done_doc(Author::Person), LETS).with_history();
    let mut w = open(host.clone(), None, (980.0, 1400.0));
    edit_one(&mut w, "Mine.");
    w.cmd(Key::Command('z'));
    assert_eq!(w.words("undo-note"), text_of("undo_empty"));
    assert_eq!(host.previews(), []);
    assert_eq!(host.done_history().unwrap().edits.len(), 1);
}
