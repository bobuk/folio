//! What the person typed and did not send stays (SPEC §7): a question, a reply, an own answer
//! and an edit, over Esc, another place, and a new window; it goes only when it was sent or
//! dropped. A host that keeps none has the window as it was.

#[path = "unfinished/changed.rs"]
mod changed;
mod common;
#[path = "unfinished/wide.rs"]
mod wide;

use common::*;
use folio_core::{
    Anchor, Author, Block, Changes, Content, Decision, DecisionOption, Document, Error, Kind, Message, MessageId,
    MessageKind, Op, Policy, Thread, ThreadState,
};
use folio_ui::{Host, MemoryHost, Notify, Place, Snapshot, Unfinished};
use rstest::rstest;
use rune::{Key, Mods};

const ONE: &str = "The blue kettle holds seven cups.";
const TWO: &str = "Green leaves stay in a tin.";
/// Words a careless store would change: spaces at the ends, empty lines, joined emoji, a
/// letter with its accent apart.
const TYPED: &str = "  Чай 👩\u{200d}🍳 cafe\u{301}?\n\n\tline two \n ";

fn choice() -> Block {
    let option = |label: &str, text: &str| DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    };
    Block {
        heading: Some("Cups".into()),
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

/// Two text blocks, a decision, and a thread on the second block.
fn doc() -> Document {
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
        blocks: vec![text_block("one", ONE), text_block("two", TWO), choice()],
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

fn host() -> MemoryHost {
    MemoryHost::new(doc(), Policy::standalone()).with_unfinished()
}

fn window(host: &MemoryHost) -> Win {
    open(host.clone(), None, (980.0, 1400.0))
}

/// The same input over another document, as when the file changed between two windows.
fn carried(from: &MemoryHost, doc: Document) -> MemoryHost {
    let to = MemoryHost::new(doc, Policy::standalone()).with_unfinished();
    for i in kept(from) {
        to.keep_unfinished(&i).unwrap();
    }
    to
}

fn kept(host: &MemoryHost) -> Vec<Unfinished> {
    host.unfinished().unwrap().unwrap()
}

fn at(host: &MemoryHost, place: &Place) -> Option<Unfinished> {
    kept(host).into_iter().find(|i| i.place == *place)
}

/// The four fields a person types in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Input {
    Ask,
    Reply,
    Own,
    Edit,
}

impl Input {
    fn place(self) -> Place {
        match self {
            Input::Ask => Place::Ask(Anchor::capture("one", ONE, 4, 15).unwrap()),
            Input::Reply => Place::Reply(tid(1)),
            Input::Own => Place::Own("cups".into()),
            Input::Edit => Place::Edit("one".into()),
        }
    }

    fn field(self) -> &'static str {
        match self {
            Input::Ask => "ask-field",
            Input::Reply => "reply-t0001",
            Input::Own => "own-field",
            Input::Edit => "edit-field",
        }
    }

    /// What the place said when the field opened, once it says something else.
    fn was(self) -> &'static str {
        match self {
            Input::Ask => "ask-was",
            Input::Own => "own-was",
            Input::Edit => "edit-was",
            Input::Reply => unreachable!("a thread shows all it said"),
        }
    }

    fn drop_button(self) -> &'static str {
        match self {
            Input::Ask => "ask-drop",
            Input::Reply => "drop-reply-t0001",
            Input::Own => "own-drop",
            Input::Edit => "edit-drop",
        }
    }

    /// Opens the field as the person does first, and puts the keyboard in it.
    fn open(self, w: &mut Win) {
        match self {
            Input::Ask => {
                w.select("md-one/b0", 4..15);
                w.comment();
            }
            Input::Reply => w.click("reply-t0001"),
            Input::Own => w.press("own-cups"),
            Input::Edit => w.double_press("md-one"),
        }
    }

    /// Opens a closed field by the row under its block; a reply's field is always there.
    fn reopen(self, w: &mut Win) {
        match self {
            Input::Ask | Input::Edit => w.press("kept-open-one-0"),
            Input::Own => w.press("kept-open-cups-0"),
            Input::Reply => w.click("reply-t0001"),
        }
    }

    fn text(self, w: &Win) -> Option<String> {
        let s = &w.rt.state;
        match self {
            Input::Ask => s.composer.as_ref().map(|c| c.edit.text.clone()),
            Input::Reply => s.replies.get(&tid(1)).map(|e| e.text.clone()),
            Input::Own | Input::Edit => s.editor.as_ref().map(|e| e.edit.text.clone()),
        }
    }

    /// Types `t` in place of what the field holds, by keys.
    fn fill(self, w: &mut Win, t: &str) {
        w.cmd(Key::Command('a'));
        if t.is_empty() {
            w.key(Key::Backspace, Mods::default());
        } else {
            w.type_text(t);
        }
        assert_eq!(
            self.text(w).as_deref(),
            Some(t),
            "{self:?}: the field changed the words"
        );
    }
}

#[rstest]
fn typed_words_are_kept_as_typed_and_open_again(
    #[values(Input::Ask, Input::Reply, Input::Own, Input::Edit)] input: Input,
    #[values(TYPED, "")] typed: &str,
) {
    let host = host();
    let mut w = window(&host);
    let d = host.document();
    input.open(&mut w);
    assert_eq!(kept(&host), [], "an open field with nothing typed is kept");
    // Emptied words are not the words before: those must not come back.
    input.fill(&mut w, "first words");
    input.fill(&mut w, typed);
    let k = at(&host, &input.place()).expect("not kept while the field is open");
    assert_eq!(k.text, typed);
    let (block, source) = match input {
        Input::Ask | Input::Edit => ("one", ONE),
        Input::Own => ("cups", "Which cups?\n\na) Glass\nb) Clay"),
        Input::Reply => ("two", "«Green»\n\nWhich leaves?\n\nSencha."),
    };
    assert_eq!(k.base, d.block(block).unwrap().content_version());
    assert_eq!(k.source, source);
    w.key(Key::Escape, Mods::default());
    if input != Input::Reply {
        assert!(!w.has(input.field()), "Esc left the field open");
    }
    input.reopen(&mut w);
    assert!(w.has(input.field()));
    assert_eq!(input.text(&w).as_deref(), Some(typed), "after Esc");
    w.cmd(Key::Command('w'));
    drop(w);
    let mut w = window(&host);
    if input != Input::Reply {
        assert!(!w.has(input.field()), "a new window opened a field by itself");
    }
    input.reopen(&mut w);
    assert_eq!(input.text(&w).as_deref(), Some(typed), "in a new window");
    assert_eq!(host.document(), d);
    assert_eq!(host.applied(), [], "something was sent");
    assert_eq!(kept(&host).len(), 1);
}

#[test]
fn the_same_words_selected_again_open_their_question() {
    let host = host();
    let mut w = window(&host);
    Input::Ask.open(&mut w);
    w.type_text("Why blue?");
    w.key(Key::Escape, Mods::default());
    w.select("md-one/b0", 0..3);
    w.comment();
    assert_eq!(
        Input::Ask.text(&w).as_deref(),
        Some(""),
        "other words have a question of their own"
    );
    w.key(Key::Escape, Mods::default());
    w.select("md-one/b0", 4..15);
    w.comment();
    assert_eq!(Input::Ask.text(&w).as_deref(), Some("Why blue?"));
}

#[test]
fn every_place_keeps_its_own_words() {
    let host = host();
    let mut w = window(&host);
    // From field to field with no Esc: each keeps what was typed in it.
    Input::Ask.open(&mut w);
    w.type_text("words one");
    w.press("ask-one");
    w.type_text("block one");
    w.press("ask-two");
    w.type_text("block two");
    Input::Edit.open(&mut w);
    Input::Edit.fill(&mut w, "edit one");
    Input::Own.open(&mut w);
    w.type_text("own cups");
    Input::Reply.open(&mut w);
    w.type_text("reply one");
    let whole = |b| Place::Ask(Anchor::whole(b));
    let want = [
        (Input::Ask.place(), "words one"),
        (whole("one"), "block one"),
        (whole("two"), "block two"),
        (Input::Edit.place(), "edit one"),
        (Input::Own.place(), "own cups"),
        (Input::Reply.place(), "reply one"),
    ];
    let got = kept(&host);
    let got: Vec<_> = got.iter().map(|i| (i.place.clone(), i.text.as_str())).collect();
    assert_eq!(got, want);
    // Dropping one leaves the rest, also in the next window.
    w.press("own-drop");
    assert!(!w.has("own-field"), "the dropped field stayed open");
    assert_eq!(at(&host, &Input::Own.place()), None);
    assert_eq!(kept(&host).len(), 5);
    let w = window(&host);
    assert!(!w.has("kept-cups-0"), "dropped words came back");
    assert!(w.has("kept-one-0") && w.has("kept-one-1") && w.has("kept-one-2") && w.has("kept-two-0"));
}

#[rstest]
#[case::ask(Input::Ask)]
#[case::reply(Input::Reply)]
#[case::own(Input::Own)]
#[case::edit(Input::Edit)]
fn sent_words_go_and_refused_ones_stay(#[case] input: Input) {
    let host = host();
    let mut w = window(&host);
    w.press("ask-two");
    w.type_text("another place");
    w.key(Key::Escape, Mods::default());
    input.open(&mut w);
    input.fill(&mut w, "to send");
    // The document is done elsewhere: every op is refused.
    host.apply(Op::person(Kind::Done { at: 1 })).unwrap();
    w.settle();
    w.click(input.field());
    let ops = host.applied().len();
    w.cmd(Key::Enter);
    assert_eq!(host.applied().len(), ops, "a done document took it");
    assert_eq!(at(&host, &input.place()).unwrap().text, "to send");
    host.apply(Op::person(Kind::Reopen)).unwrap();
    w.settle();
    w.click(input.field());
    w.cmd(Key::Enter);
    assert_eq!(host.applied().len(), ops + 2, "it was not sent once");
    let left: Vec<_> = kept(&host).into_iter().map(|i| i.text).collect();
    assert_eq!(left, ["another place"]);
    let w = window(&host);
    assert_ne!(input.text(&w).as_deref(), Some("to send"), "sent words came back");
    assert_eq!(host.applied().len(), ops + 2, "a new window sent something");
}

#[rstest]
#[case::ask(Input::Ask)]
#[case::reply(Input::Reply)]
#[case::own(Input::Own)]
#[case::edit(Input::Edit)]
fn dropped_words_do_not_come_back(#[case] input: Input) {
    let host = host();
    let mut w = window(&host);
    input.open(&mut w);
    assert!(!w.has(input.drop_button()), "there is nothing to drop yet");
    input.fill(&mut w, "to drop");
    w.press(input.drop_button());
    assert_eq!(kept(&host), []);
    let w = window(&host);
    assert_ne!(input.text(&w).as_deref(), Some("to drop"));
    assert_eq!(host.applied(), []);
}

/// The block changed between two windows: what it said shows with its new words, the first save
/// is refused, and only a second one writes over them.
#[rstest]
#[case::own(Input::Own, "cups", ["Which cups?", "a) Glass", "b) Clay"], "Which cups now?")]
#[case::edit(Input::Edit, "one", [ONE; 3], "The agent's words.")]
fn words_on_a_changed_block_are_saved_only_on_a_second_save(
    #[case] input: Input,
    #[case] block: &str,
    #[case] was: [&str; 3],
    #[case] now: &str,
) {
    let first = host();
    let mut w = window(&first);
    input.open(&mut w);
    input.fill(&mut w, "my words");
    let mut changed = doc();
    for b in &mut changed.blocks {
        match &mut b.content {
            Content::Text { text } => *text = "The agent's words.".into(),
            Content::Decision(d) => d.question = "Which cups now?".into(),
        }
    }
    changed.threads.clear();
    let host = carried(&first, changed);
    let old = host.document().block(block).unwrap().content_version();
    let both_show = |w: &Win| {
        let said = w.words(input.was());
        assert!(was.iter().all(|t| said.contains(t)), "what the block said: {said}");
        assert!(!said.contains(now), "the new words stand as the old ones: {said}");
        let block = w.words(&format!("block-{block}"));
        assert!(block.contains(now), "what it says now: {block}");
    };
    let mut w = window(&host);
    input.reopen(&mut w);
    both_show(&w);
    w.cmd(Key::Enter);
    both_show(&w);
    assert_eq!(host.applied(), [], "the first save wrote over new words");
    assert!(w.has(input.field()), "the words closed on a refusal");
    assert_eq!(input.text(&w).as_deref(), Some("my words"));
    // The confirmation is for this window: a new one asks for it again.
    assert_ne!(at(&host, &input.place()).unwrap().base, old);
    w.cmd(Key::Enter);
    assert_eq!(host.applied().len(), 1, "the second save did not write");
    assert_eq!(kept(&host), []);
}

#[rstest]
#[case::gone("The red pot.")]
#[case::twice("a blue kettle, a blue kettle,")]
fn a_question_whose_words_moved_on_stays_with_what_the_block_said(#[case] now: &str) {
    let first = host();
    let mut w = window(&first);
    Input::Ask.open(&mut w);
    w.type_text("Why blue?");
    let mut changed = doc();
    changed.blocks[0] = text_block("one", now);
    let host = carried(&first, changed);
    let mut w = window(&host);
    Input::Ask.reopen(&mut w);
    assert!(w.has("ask-was"), "what the block said does not show");
    w.press("ask-send");
    assert_eq!(host.applied(), [], "the question went to other words");
    assert!(w.has("page-error"));
    assert_eq!(Input::Ask.text(&w).as_deref(), Some("Why blue?"));
    assert_eq!(
        kept(&host)[0].place,
        Input::Ask.place(),
        "the question points elsewhere"
    );
}

/// The block or the thread is gone (or closed, or a block of another kind).
#[rstest]
#[case::ask(Input::Ask)]
#[case::reply(Input::Reply)]
#[case::own(Input::Own)]
#[case::edit(Input::Edit)]
fn words_with_no_place_left_can_be_read_copied_and_dropped(#[case] input: Input) {
    let first = host();
    let mut w = window(&first);
    input.open(&mut w);
    input.fill(&mut w, TYPED);
    let without = |f: fn(&mut Document)| {
        let mut d = doc();
        f(&mut d);
        d
    };
    let mut docs = vec![match input {
        Input::Reply => without(|d| d.threads.clear()),
        _ => without(|d| d.blocks.retain(|b| b.id == "two")),
    }];
    match input {
        Input::Reply => docs.push(without(|d| d.threads[0].state = ThreadState::Closed)),
        Input::Edit => docs.push(without(|d| {
            d.blocks[0] = Block {
                id: "one".into(),
                ..choice()
            }
        })),
        Input::Own => docs.push(without(|d| d.blocks[2] = text_block("cups", "Glass."))),
        Input::Ask => {}
    }
    for d in docs {
        let host = carried(&first, d);
        let mut w = window(&host);
        assert!(w.has("lost-text-0") && w.has("lost-was-0"));
        w.press("lost-copy-0");
        let copied = w.rt.take_copy_request().map(|c| c.content().text().to_owned());
        assert_eq!(copied.as_deref(), Some(TYPED));
        assert_eq!(host.applied(), []);
        assert_eq!(kept(&host).len(), 1, "it went by itself");
        w.press("lost-drop-0");
        assert!(!w.has("lost"));
        assert_eq!(kept(&host), []);
    }
}

#[test]
fn words_the_host_could_not_keep_stay_in_the_window_with_the_reason_and_are_tried_again() {
    let host = host();
    let mut w = window(&host);
    Input::Edit.open(&mut w);
    Input::Edit.fill(&mut w, "kept");
    host.break_unfinished(Some("no room"));
    Input::Edit.fill(&mut w, "not kept");
    assert!(w.has("kept-error"), "the failure does not show");
    assert_eq!(kept(&host)[0].text, "kept", "the words before went");
    w.key(Key::Escape, Mods::default());
    Input::Edit.reopen(&mut w);
    assert_eq!(Input::Edit.text(&w).as_deref(), Some("not kept"));
    host.break_unfinished(None);
    w.rt.update(|s, _| s.clock = || clock() + 1);
    w.settle();
    assert_eq!(kept(&host)[0].text, "not kept");
    assert!(!w.has("kept-error"));
}

#[test]
fn dropped_words_the_host_still_has_are_taken_away_later() {
    let host = host();
    let mut w = window(&host);
    Input::Own.open(&mut w);
    w.type_text("x");
    host.break_unfinished(Some("no room"));
    w.press("own-drop");
    assert!(w.has("kept-error") && !w.has("kept-cups-0"));
    host.break_unfinished(None);
    w.rt.update(|s, _| s.clock = || clock() + 1);
    w.settle();
    assert_eq!(kept(&host), []);
}

/// Done takes no words away: the ones the host has stay with it, and the ones nobody has hold the
/// window open, with the reason.
#[rstest]
#[case::kept_by_the_host(true)]
#[case::kept_by_nobody(false)]
fn done_waits_for_words_that_would_go_with_the_window(#[case] keeps: bool) {
    let host = MemoryHost::new(doc(), Policy::standalone());
    let host = if keeps { host.with_unfinished() } else { host };
    let mut w = window(&host);
    w.click("reply-t0001");
    host.break_unfinished(Some("no room"));
    w.type_text("From where?");
    let closes = |w: &mut Win| {
        w.cmd(Key::Command('d'));
        w.settle();
        w.rt.take_shell_request() == Some(rune::Shell::Close)
    };
    assert!(!closes(&mut w));
    assert_eq!((host.applied(), host.document().done()), (vec![], false));
    let why = w.words("done-error");
    assert_eq!(why.contains("no room"), keeps, "{why}");
    assert!(w.words("reply-t0001").contains("From where?"), "the words went");
    if keeps {
        host.break_unfinished(None);
    } else {
        w.cmd(Key::Enter);
        assert!(!w.has("done-error"), "the reason stayed after the words were sent");
    }
    assert!(closes(&mut w));
    assert!(host.document().done() && !w.has("done-error"));
    if keeps {
        let thread = Place::Reply(tid(1));
        assert_eq!(at(&host, &thread).unwrap().text, "From where?");
    }
}

/// A host written before unfinished input: only what [`Host`] asked for then.
struct Legacy(MemoryHost);

impl Host for Legacy {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }
    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.0.apply(op)
    }
    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }
}

#[test]
fn a_host_that_keeps_none_has_the_window_as_it_was() {
    let inner = MemoryHost::new(doc(), Policy::standalone());
    let mut w = open_host(Legacy(inner.clone()), inner, (980.0, 1400.0));
    let fields = |w: &Win| {
        let els = w.rt.elements();
        let mine = els.iter().filter(|e| {
            ["ask-pop", "ask-inline", "edit-one", "own-cups", "thread-", "head"]
                .iter()
                .any(|p| e.path.contains(p))
        });
        let line = |e: &rune::ElementInfo| {
            let words = e.text.clone().filter(|t| !t.is_empty());
            (e.key.is_some() || words.is_some())
                .then(|| format!("{} {}", e.key.clone().unwrap_or_default(), words.unwrap_or_default()))
        };
        mine.filter_map(line).collect::<Vec<_>>().join("\n")
    };
    let mut all = vec![fields(&w)];
    w.press("ask-two");
    w.type_text("a question");
    // Esc does not take words nobody keeps.
    w.key(Key::Escape, Mods::default());
    all.push(fields(&w));
    w.press("ask-cancel");
    w.double_press("md-one");
    w.type_text("an edit");
    w.click("reply-t0001");
    w.type_text("a reply");
    all.push(fields(&w));
    w.press("edit-cancel");
    all.push(fields(&w));
    insta::assert_snapshot!(all.join("\n--\n"));
}
