//! What the window says about the agent: on each decision, on a block that waits for a
//! rewrite, and on its one line; the request it copies. The clock is the test's own, and the
//! host says nothing when only time passes.

mod common;
#[path = "agent_state/motion.rs"]
mod motion;

use std::cell::Cell;

use common::*;
use folio_core::{
    Attrs, Author, Content, Decision, DecisionOption, Document, Kind, MessageId, MessageKind, NewBlock, Op, Policy,
    Tldr, apply,
};
use folio_ui::status::{self, FRESH, Line, Step};
use folio_ui::{AgentStatus, Host, Lang, MemoryHost, Options, PickWork, Rewriting, Window, Working, texts};
use rstest::rstest;
use rune::{App, Env};

/// When the window opens.
const T: i64 = 1_000;
const PATH: &str = "/work/notes/plan.md";

thread_local! {
    static NOW: Cell<i64> = const { Cell::new(T) };
}

fn now() -> i64 {
    NOW.get()
}

fn block(id: &str, heading: &str, depends_on: &[&str], content: Content) -> NewBlock {
    NewBlock {
        id: id.into(),
        section: None,
        heading: Some(heading.into()),
        attrs: Attrs::default(),
        depends_on: depends_on.iter().map(|d| d.to_string()).collect(),
        content,
    }
}

fn text(words: &str) -> Content {
    Content::Text { text: words.into() }
}

fn choice(question: &str) -> Content {
    let option = |label: &str, text: &str| DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    };
    Content::Decision(Decision {
        question: question.into(),
        options: vec![option("a", "SQLite"), option("b", "Files")],
        chosen: Some(0),
        own: None,
        recommended: Some(0),
        reason: String::new(),
        decided_by: Author::Agent,
        confirmed_at: None,
        waits: None,
        product: false,
    })
}

/// Decisions alone, with no question: one two blocks depend on, one nothing depends on.
fn plan() -> Document {
    let write = Op::agent(Kind::Write {
        tldr: Tldr::default(),
        blocks: vec![
            block("store", "Store", &[], choice("Where do notes live?")),
            block("steps", "Steps", &["store"], text("Make a table.")),
            block("risks", "Risks", &["store"], text("None.")),
            block("colour", "Colour", &[], choice("Which colour?")),
        ],
    });
    apply(&Document::default(), write, &Policy::standalone())
        .unwrap()
        .document
}

fn step_by(d: &Document, op: Op) -> Document {
    apply(d, op, &Policy::standalone()).unwrap().document
}

fn pick(block: &str, option: usize) -> Op {
    Op::person(Kind::Pick {
        block: block.into(),
        option,
        base: None,
    })
}

fn chosen_at(at: i64) -> PickWork {
    PickWork {
        at,
        ..PickWork::default()
    }
}

fn work(blocks: &[&str], note: &str, at: i64) -> Option<Rewriting> {
    Some(Rewriting {
        blocks: blocks.iter().map(|b| b.to_string()).collect(),
        note: note.into(),
        at,
    })
}

/// A reader that runs since `since` and polled last at `at`.
fn reader(since: i64, at: i64) -> AgentStatus {
    AgentStatus {
        since: Some(since),
        last_seen: Some(at),
        ..AgentStatus::default()
    }
}

struct Win {
    rt: rune::Runtime<Window>,
    host: MemoryHost,
}

fn open(doc: Document, lang: Lang, path: Option<&str>) -> Win {
    NOW.set(T);
    let mut host = MemoryHost::new(doc, Policy::standalone());
    if let Some(p) = path {
        host = host.with_document_path(p);
    }
    let h = host.clone();
    let options = Options {
        lang,
        ..Options::default()
    };
    let mut rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(h, options, now))
        .headless_runtime(SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    let mut w = Win { rt, host };
    w.at(T);
    w
}

impl Win {
    /// Time passes to `now`; the window draws again. The host is not touched.
    fn at(&mut self, now: i64) {
        NOW.set(now);
        for _ in 0..3 {
            self.rt.frame(1.0);
        }
    }

    fn words(&self, key: &str) -> Option<String> {
        self.rt
            .element_details(key)
            .and_then(|e| e.displayed_text().map(str::to_string))
    }

    /// What the list of what holds Done says of this thing.
    fn hold(&self, key: &str) -> Option<String> {
        let els = self.rt.elements();
        els.into_iter().find(|e| e.key.as_deref() == Some(key))?.label
    }

    fn line(&self) -> String {
        self.words("agent-words").unwrap_or_default()
    }

    fn press(&mut self, key: &str) {
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.at(now());
    }
}

#[test]
fn a_choice_waits_until_the_agents_own_word_then_goes_to_seen_rewriting_and_complete() {
    let mut p = chosen_at(T);
    assert_eq!(
        status::step(&p, T + 10 * FRESH),
        Step::Waiting,
        "no age is a word of the agent"
    );
    p.acked = Some(T + 5);
    p.work = work(&[], "reads", T + 5);
    assert_eq!(status::step(&p, T + 6), Step::Seen("reads".into()));
    p.work = work(&["steps", "risks"], "", T + 10);
    let blocks = vec!["steps".to_string(), "risks".to_string()];
    assert_eq!(status::step(&p, T + 10 + FRESH - 1), Step::Rewriting(blocks));
    assert_eq!(
        status::step(&p, T + 10 + FRESH),
        Step::Seen(String::new()),
        "a claim of work goes stale, the acknowledgement stays"
    );
    p.work = None;
    p.completed = Some(T + 200);
    assert_eq!(status::step(&p, T + 10 * FRESH), Step::Complete);
}

/// One choice made at T, a reader that runs all the time, and nothing else.
#[rstest]
#[case::at_once(T, Line::Awaiting(1))]
#[case::a_second_before(T + 119, Line::Awaiting(1))]
#[case::two_minutes(T + 120, Line::Silent(1))]
#[case::long_after(T + 900, Line::Silent(1))]
fn a_polling_reader_is_silent_two_minutes_after_the_choice(#[case] now: i64, #[case] want: Line) {
    let mut a = reader(T - 500, now);
    a.picks.insert("store".into(), chosen_at(T));
    assert_eq!(status::line(&plan(), &a, T - 500, now), Some(want));
}

#[test]
fn the_reader_that_stopped_and_the_one_that_was_lost_both_stop_the_line() {
    let d = plan();
    let mut a = reader(T, T + 30);
    assert_eq!(status::line(&d, &a, T, T + 30 + 119), Some(Line::Listening));
    assert_eq!(
        status::line(&d, &a, T, T + 30 + 120),
        Some(Line::Stopped),
        "a lost heartbeat"
    );
    a.stopped = true;
    assert_eq!(
        status::line(&d, &a, T, T + 30),
        Some(Line::Stopped),
        "an orderly exit, at once"
    );
    let back = reader(T + 40, T + 40);
    assert_eq!(status::line(&d, &back, T, T + 40), Some(Line::Listening));
    let done = step_by(&d, Op::person(Kind::Done { at: T }));
    assert_eq!(
        status::line(&done, &a, T, T + 900),
        None,
        "after Done nobody has to watch"
    );
}

#[test]
fn a_new_window_gives_the_agent_two_minutes_to_come() {
    let d = plan();
    let none = AgentStatus::default();
    assert_eq!(status::line(&d, &none, T, T + 119), Some(Line::Connecting));
    assert_eq!(status::line(&d, &none, T, T + 120), Some(Line::Stopped));
    let yesterday = reader(T - 90_000, T - 80_000);
    assert_eq!(status::line(&d, &yesterday, T, T + 1), Some(Line::Connecting));
}

#[test]
fn a_busy_agent_leaves_the_other_event_waiting_and_silence_counts_from_its_last_word() {
    let d = plan();
    let mut a = reader(T, T + 200);
    a.picks.insert("store".into(), chosen_at(T + 1));
    a.picks.insert("colour".into(), chosen_at(T + 2));
    let store = a.picks.get_mut("store").unwrap();
    store.acked = Some(T + 150);
    store.work = work(&["steps"], "", T + 150);
    store.needs = vec!["steps".into()];
    a.active = Some(T + 150);
    assert_eq!(status::line(&d, &a, T, T + 200), Some(Line::Busy(1)));
    assert_eq!(status::step(&a.picks["colour"], T + 200), Step::Waiting);

    let store = a.picks.get_mut("store").unwrap();
    store.work = None;
    store.completed = Some(T + 210);
    a.active = Some(T + 210);
    a.last_seen = Some(T + 330);
    assert_eq!(status::line(&d, &a, T, T + 329), Some(Line::Awaiting(1)));
    assert_eq!(status::line(&d, &a, T, T + 330), Some(Line::Silent(1)));

    a.since = Some(T + 340);
    a.last_seen = Some(T + 340);
    assert_eq!(
        status::line(&d, &a, T, T + 341),
        Some(Line::Awaiting(1)),
        "monitoring came back"
    );
    a.picks.get_mut("colour").unwrap().acked = Some(T + 342);
    assert_eq!(
        status::line(&d, &a, T, T + 343),
        Some(Line::Listening),
        "nothing to rewrite, nothing waits"
    );
}

#[test]
fn a_seen_choice_waits_again_when_the_work_it_needs_goes_stale() {
    let mut a = reader(T, T);
    let p = PickWork {
        at: T,
        acked: Some(T),
        work: work(&["steps"], "", T),
        completed: None,
        needs: vec!["steps".into()],
    };
    a.picks.insert("store".into(), p);
    let mut at = |s: i64| {
        a.last_seen = Some(T + s);
        status::line(&plan(), &a, T, T + s)
    };
    assert!(matches!(at(119), Some(Line::Working { .. })));
    assert_eq!(at(120), Some(Line::Awaiting(1)));
    assert_eq!(at(240), Some(Line::Silent(1)));
}

#[test]
fn an_agent_that_works_between_two_waits_is_not_called_gone() {
    let d = plan();
    let mut a = reader(T, T);
    a.picks.insert("colour".into(), chosen_at(T + 100));
    a.active = Some(T + 290);
    a.picks.insert(
        "store".into(),
        PickWork {
            at: T,
            acked: Some(T + 5),
            work: work(&["steps"], "", T + 290),
            ..PickWork::default()
        },
    );
    assert_eq!(status::line(&d, &a, T, T + 300), Some(Line::Busy(1)));
    // It began the work and then its reader ended: nobody will hear of the other choice.
    a.stopped = true;
    a.last_seen = Some(T + 295);
    assert_eq!(status::line(&d, &a, T, T + 300), Some(Line::Stopped));
    a.last_seen = Some(T + 280);
    assert_eq!(
        status::line(&d, &a, T, T + 300),
        Some(Line::Busy(1)),
        "its word is newer"
    );
}

#[test]
fn only_a_word_about_the_question_takes_it_off_the_line_and_its_note_goes_stale() {
    let ask = |block: &str| {
        Op::person(Kind::Ask {
            thread: None,
            block: block.into(),
            range: None,
            text: "why?".into(),
            kind: MessageKind::Question,
        })
    };
    let d = step_by(&step_by(&plan(), ask("steps")), ask("risks"));
    let q = |n| MessageId::new(tid(n), 1);
    let mut a = reader(T, T);
    a.asked = [(q(1), T), (q(2), T)].into();
    assert_eq!(status::line(&d, &a, T, T + 1), Some(Line::Awaiting(2)));
    let note = Working {
        note: "reads notes.rs".into(),
        at: T + 10,
    };
    a.working.insert(q(1), note);
    a.active = Some(T + 10);
    assert_eq!(status::line(&d, &a, T, T + 11), Some(Line::Busy(1)));
    let live = |t: usize, now| status::live(&d.threads[t], &a, T, now);
    assert_eq!(live(0, T + 11), Some(status::Live::Answering("reads notes.rs".into())));
    assert_eq!(live(1, T + 11), Some(status::Live::Queued));
    let mut polling = a.clone();
    polling.last_seen = Some(T + 130);
    assert_eq!(
        status::live(&d.threads[0], &polling, T, T + 130),
        Some(status::Live::Queued)
    );
}

#[test]
fn the_window_changes_its_line_as_time_passes_with_no_word_from_the_host() {
    let mut w = open(plan(), Lang::En, Some(PATH));
    assert_eq!(w.line(), "The agent has not connected yet");
    let before = w.host.document();
    w.host.set_agent(|a| {
        *a = reader(T, T + 600);
        a.picks.insert("colour".into(), chosen_at(T));
    });
    w.at(T + 119);
    assert!(w.line().starts_with("The agent is watching but"), "{}", w.line());
    assert!(w.rt.find("copy-request").is_none());
    w.at(T + 120);
    assert!(w.line().starts_with("The agent has not responded"), "{}", w.line());
    assert!(w.rt.find("copy-request").is_some());
    w.at(T + 720);
    assert_eq!(w.line(), "The agent is no longer watching the document");
    assert_eq!(w.host.document(), before);
    assert!(w.host.applied().is_empty());
}

#[test]
fn a_decision_and_its_blocks_say_where_the_agent_is() {
    let mut w = open(plan(), Lang::En, Some(PATH));
    w.press("opt-store-1");
    let needs = vec!["steps".to_string(), "risks".to_string()];
    w.host.set_agent(|a| {
        *a = reader(T, T);
        let p = PickWork { needs, ..chosen_at(T) };
        a.picks.insert("store".into(), p);
    });
    w.at(T + 1);
    assert_eq!(w.words("step-store").as_deref(), Some("waiting for the agent"));
    w.press("remaining");
    assert_eq!(
        w.hold("hold-block-steps").as_deref(),
        Some("Steps: waiting to be rewritten · Agent")
    );
    w.host.set_agent(|a| {
        let p = a.picks.get_mut("store").unwrap();
        p.acked = Some(T + 2);
        p.work = work(&["steps"], "", T + 2);
    });
    w.at(T + 3);
    assert_eq!(
        w.words("step-store").as_deref(),
        Some("the agent is rewriting: «Steps»")
    );
    assert_eq!(w.line(), "The agent is rewriting: «Steps»");
    let hold = |w: &Win, id| w.hold(&format!("hold-block-{id}"));
    assert_eq!(
        hold(&w, "steps").as_deref(),
        Some("Steps: the agent is writing · Agent")
    );
    assert_eq!(
        hold(&w, "risks").as_deref(),
        Some("Risks: waiting to be rewritten · Agent")
    );
    w.at(T + 2 + FRESH);
    assert_eq!(w.words("step-store").as_deref(), Some("the agent has seen it"));
    assert_eq!(
        hold(&w, "steps").as_deref(),
        Some("Steps: waiting to be rewritten · Agent"),
        "the claim is stale"
    );
    w.host
        .set_agent(|a| a.picks.get_mut("store").unwrap().completed = Some(T + 130));
    w.at(T + 131);
    assert_eq!(w.words("step-store").as_deref(), Some("the agent has dealt with it"));
}

#[test]
fn a_press_on_the_option_the_agent_proposed_confirms_it_once() {
    let mut w = open(plan(), Lang::En, Some(PATH));
    w.press("opt-colour-0");
    assert_eq!(w.host.applied().len(), 1, "the confirmation did not go to the host");
    let doc = w.host.document();
    assert!(doc.block("colour").unwrap().content.decision().unwrap().confirmed());
    w.press("opt-colour-0");
    assert_eq!(w.host.applied().len(), 1, "the person's own choice again is no choice");
}

#[rstest]
#[case(Lang::Ru, "Скопировать просьбу агенту", "Скопировано", "Продолжи обсуждение")]
#[case(Lang::En, "Copy a request for the agent", "Copied", "Go on with the discussion")]
#[case(Lang::Uk, "Скопіювати прохання агентові", "Скопійовано", "Продовж обговорення")]
fn a_stopped_reader_offers_a_request_to_copy_in_the_persons_language(
    #[case] lang: Lang,
    #[case] button: &str,
    #[case] copied: &str,
    #[case] start: &str,
) {
    let mut w = open(plan(), lang, Some(PATH));
    let board = rune::clipboard::memory();
    w.rt.use_clipboard(&board);
    w.host.set_agent(|a| *a = reader(T, T));
    w.at(T + 1);
    assert_eq!(w.line(), texts::t(lang, "agent_listening"));
    assert!(w.rt.find("copy-request").is_none(), "nobody has to be called back");

    w.host.set_agent(|a| a.stopped = true);
    w.at(T + 2);
    assert_eq!(w.line(), texts::t(lang, "agent_stopped"));
    let shown = |w: &Win| w.rt.elements().iter().any(|e| e.text.as_deref() == Some(button));
    assert!(shown(&w), "no button «{button}»");
    w.press("copy-request");
    let got = board.text().expect("nothing on the clipboard").to_string();
    assert!(got.starts_with(start) && got.contains(PATH), "{got}");
    assert!(w.rt.elements().iter().any(|e| e.text.as_deref() == Some(copied)));
    assert!(w.host.applied().is_empty(), "copying is no op on the document");

    w.host.set_agent(|a| *a = reader(T + 3, T + 3));
    w.at(T + 3);
    assert!(w.rt.find("copy-request").is_none());
    w.host.set_agent(|a| a.stopped = true);
    w.at(T + 4);
    assert!(shown(&w), "the button still says that it copied");
}

#[test]
fn a_host_that_watches_its_agent_itself_has_no_line_and_no_new_words() {
    let marked = step_by(&plan(), pick("store", 1));
    let mut w = open(marked, Lang::En, None);
    w.host.agent_seen(T);
    w.at(T + 900);
    assert!(w.host.document_path().is_none());
    assert!(w.rt.find("agent-line").is_none() && w.rt.find("step-store").is_none());
    w.press("remaining");
    assert_eq!(
        w.hold("hold-block-steps").as_deref(),
        Some("Steps: waiting to be rewritten · Agent")
    );
    w.press("opt-colour-0");
    assert!(w.host.applied().is_empty(), "CM's window sends no such choice");
}
