//! Calling the agent from the window: where the button is, what the person reads before anything
//! starts, the run and its end, in three languages; and a host that knows nothing of calls. The
//! clock is the test's own.

mod common;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;

use common::{SIZE, clock, text_block, tid};
use folio_core::{Changes, Document, Error, Kind, MessageId, MessageKind, Op, Policy, apply};
use folio_ui::{
    Action, AgentStatus, Call, CallError, Calling, Failure, Host, Lang, MemoryHost, Notify, Offer, Options, Run,
    Snapshot, Terms, Unfit, Window,
};
use rstest::rstest;
use rune::{App, Env, Key, KeyEvent, Mods};

const PATH: &str = "/work/notes/plan.md";
const PROGRAM: &str = "/opt/acme/bin/claude";

thread_local! {
    static NOW: Cell<i64> = const { Cell::new(0) };
}

fn now() -> i64 {
    NOW.get()
}

fn doc() -> Document {
    let d = Document {
        blocks: vec![text_block("goal", "Notes open with no network.")],
        ..Document::default()
    };
    step(&d, ask("Why?"))
}

fn ask(text: &str) -> Op {
    Op::person(Kind::Ask {
        thread: None,
        block: "goal".into(),
        range: None,
        text: text.into(),
        kind: MessageKind::Question,
    })
}

fn step(d: &Document, op: Op) -> Document {
    apply(d, op, &Policy::standalone()).unwrap().document
}

/// A reader that polls at `at`, and the question that waits since the window opened.
fn polls(at: i64) -> AgentStatus {
    AgentStatus {
        last_seen: Some(at),
        since: Some(clock()),
        asked: BTreeMap::from([(MessageId::new(tid(1), 1), clock())]),
        ..AgentStatus::default()
    }
}

fn terms() -> Terms {
    Terms {
        agent: "Claude Code".into(),
        program: PROGRAM.into(),
        real: Some("/opt/acme/lib/claude-2".into()),
        directory: "/work/notes".into(),
        actions: vec![
            Action::ReadFolder,
            Action::EditFolder,
            Action::Commands,
            Action::Never(vec!["Read(**/.env)".into(), "Bash".into()]),
            Action::Variables(vec!["ACME_KEY".into()]),
        ],
        mark: "m1".into(),
    }
}

fn ready(agreed: bool, conversation: bool) -> Calling {
    offers(Offer::Ready {
        terms: terms(),
        agreed,
        conversation,
    })
}

fn offers(offer: Offer) -> Calling {
    Calling {
        offer,
        run: None,
        failure: None,
    }
}

fn runs(run: Run) -> Calling {
    Calling {
        run: Some(run),
        ..ready(true, true)
    }
}

struct Win {
    rt: rune::Runtime<Window>,
    host: MemoryHost,
    t: f64,
}

/// The window two minutes after the question: a reader polls and its agent is silent.
fn silent(calling: Option<Calling>, lang: Lang) -> Win {
    NOW.set(clock());
    let host = MemoryHost::new(doc(), Policy::standalone()).with_document_path(PATH);
    host.set_calling(calling);
    host.set_agent(|a| *a = polls(clock()));
    let mut w = open(host.clone(), host, lang);
    w.host.set_agent(|a| *a = polls(clock() + 130));
    w.at(clock() + 130);
    w
}

fn open(host: impl Host, inner: MemoryHost, lang: Lang) -> Win {
    open_at(host, inner, lang, SIZE)
}

fn open_at(host: impl Host, inner: MemoryHost, lang: Lang, size: (f32, f32)) -> Win {
    let options = Options {
        lang,
        ..Options::default()
    };
    let mut rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(host, options, now))
        .headless_runtime(size, Env::new(true, 1.0));
    rt.frame(0.0);
    let mut w = Win {
        rt,
        host: inner,
        t: 0.0,
    };
    w.at(now());
    w
}

impl Win {
    fn at(&mut self, at: i64) {
        NOW.set(at);
        for _ in 0..3 {
            self.t += 6.0;
            self.rt.frame(self.t);
        }
    }

    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    /// The text of an element, or the label of a button.
    fn words(&self, key: &str) -> String {
        let e = self.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key));
        e.and_then(|e| e.text.or(e.accessible_name)).unwrap_or_default()
    }

    fn press(&mut self, key: &str) {
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.at(now());
    }

    fn call(&mut self) {
        self.press("call-agent");
    }
}

fn at_question() -> String {
    format!("call-{}", tid(1))
}

#[rstest]
#[case::on_the_line("call-agent".to_string())]
#[case::at_the_question(at_question())]
fn the_person_calls_from_the_line_and_from_the_question(#[case] key: String) {
    let mut w = silent(Some(ready(true, true)), Lang::En);
    w.press(&key);
    let want = Call {
        terms: terms(),
        agrees: false,
        new_conversation: false,
    };
    assert_eq!(w.host.calls(), [want], "allowed before: it starts at once");
    assert!(!w.has("call-panel"));
    assert!(w.has("copy-request"), "going back by hand stays");
}

#[test]
fn the_button_is_there_only_when_the_agent_is_silent_or_gone() {
    NOW.set(clock());
    let host = MemoryHost::new(doc(), Policy::standalone()).with_document_path(PATH);
    host.set_calling(Some(ready(true, true)));
    host.set_agent(|a| *a = polls(clock()));
    let mut w = open(host.clone(), host, Lang::En);
    let shown = |w: &Win| (w.has("call-agent"), w.has(&at_question()));
    assert_eq!(shown(&w), (false, false), "it may still answer");
    w.host.set_agent(|a| *a = polls(clock() + 130));
    w.at(clock() + 130);
    assert_eq!(shown(&w), (true, true), "silent");
    let mut gone = polls(clock() + 130);
    gone.stopped = true;
    gone.active = Some(clock() + 129);
    w.host.set_agent(|a| *a = gone);
    w.at(clock() + 131);
    assert_eq!(shown(&w), (true, true), "stopped");
    let mut back = polls(clock() + 140);
    back.since = Some(clock() + 139);
    w.host.set_agent(|a| *a = back);
    w.at(clock() + 140);
    assert_eq!(shown(&w), (false, false), "it came back");
}

#[test]
fn before_the_first_start_the_person_reads_the_program_the_folder_and_the_rights() {
    let mut w = silent(Some(ready(false, true)), Lang::En);
    w.call();
    assert!(w.host.calls().is_empty(), "nothing starts before they allow it");
    assert_eq!(w.words("call-title"), "Let folio start the agent?");
    let program = w.words("call-program");
    assert!(
        program.contains(PROGRAM) && program.contains("/opt/acme/lib/claude-2"),
        "{program}"
    );
    assert!(w.words("call-folder").contains("/work/notes"));
    let may: Vec<String> = (0..5).map(|n| w.words(&format!("call-action-{n}"))).collect();
    assert!(may[0].contains("read files in this folder"), "{may:?}");
    assert!(may[1].contains("change files"), "{may:?}");
    assert!(may[3].contains("Read(**/.env), Bash"), "{may:?}");
    assert!(may[4].contains("ACME_KEY"), "{may:?}");
    assert!(w.words("call-secrets").contains("hold secrets"));
    assert!(w.words("call-note").contains("this document only"));
    assert!(may[2].contains("folio’s commands"), "{may:?}");

    w.press("call-close");
    assert!(
        !w.has("call-panel") && w.host.calls().is_empty(),
        "a refusal starts nothing"
    );
    w.press(&at_question());
    w.press("call-allow");
    let calls = w.host.calls();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].agrees && !calls[0].new_conversation);
    assert_eq!(calls[0].terms, terms(), "what they saw is what they allowed");
}

/// The rules of the agent's settings may be many, and the window small.
#[rstest]
#[case(Lang::Ru)]
#[case(Lang::En)]
#[case(Lang::Uk)]
fn a_long_list_of_rules_leaves_the_warning_and_the_buttons_in_the_smallest_window(#[case] lang: Lang) {
    NOW.set(clock());
    let host = MemoryHost::new(doc(), Policy::standalone())
        .with_document_path(PATH)
        .with_navigation();
    let mut t = terms();
    t.actions = vec![Action::Never(
        (0..60).map(|n| format!("Read(**/private-{n}/**)")).collect(),
    )];
    host.set_calling(Some(offers(Offer::Ready {
        terms: t,
        agreed: false,
        conversation: true,
    })));
    let mut gone = polls(clock());
    gone.stopped = true;
    host.set_agent(|a| *a = gone);
    let size = (560.0, 420.0);
    let mut w = open_at(host.clone(), host, lang, size);
    w.call();
    for key in [
        "call-title",
        "call-program",
        "call-secrets",
        "call-note",
        "call-allow",
        "call-close",
    ] {
        let els = w.rt.elements();
        let [_, y, _, h] = els.iter().find(|e| e.key.as_deref() == Some(key)).unwrap().rect;
        assert!(y >= 0.0 && y + h <= size.1, "{key} at {y}, {h} high");
    }
    w.press("call-allow");
    assert_eq!(w.host.calls().len(), 1);
}

#[test]
fn escape_closes_the_question_and_starts_nothing() {
    let mut w = silent(Some(ready(false, true)), Lang::En);
    w.call();
    assert!(w.has("call-panel"));
    w.rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    w.at(now());
    assert!(!w.has("call-panel") && w.host.calls().is_empty());
}

/// The search and the question about the call are both open: Esc closes them one by one.
#[test]
fn escape_closes_the_search_before_the_question() {
    NOW.set(clock() + 130);
    let host = MemoryHost::new(doc(), Policy::standalone())
        .with_document_path(PATH)
        .with_navigation();
    host.set_calling(Some(ready(false, true)));
    host.set_agent(|a| {
        *a = polls(clock() + 130);
        a.stopped = true;
    });
    let mut w = open(host.clone(), host, Lang::En);
    w.press("nav-search");
    assert!(w.has("search-close"));
    w.call();
    let esc = |w: &mut Win| {
        w.rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        w.at(now());
    };
    esc(&mut w);
    assert!(!w.has("search-close") && w.has("call-panel"));
    w.call();
    esc(&mut w);
    assert!(!w.has("call-panel") && w.host.calls().is_empty());
}

#[rstest]
#[case::reads_everything(Action::ReadAll, "any file you can read")]
#[case::a_sandbox(Action::Sandbox, "in a sandbox")]
#[case::own_limits(Action::Own(true), "folio cannot check it")]
fn a_wide_right_is_said_plainly(#[case] action: Action, #[case] words: &str) {
    let mut t = terms();
    t.actions = vec![action];
    let mut w = silent(
        Some(offers(Offer::Ready {
            terms: t,
            agreed: false,
            conversation: true,
        })),
        Lang::En,
    );
    w.call();
    assert!(w.words("call-action-0").contains(words), "{}", w.words("call-action-0"));
}

#[rstest]
#[case::allowed_before(true)]
#[case::never_allowed(false)]
fn a_new_conversation_is_a_question_of_its_own(#[case] agreed: bool) {
    let mut w = silent(Some(ready(agreed, false)), Lang::En);
    w.call();
    if !agreed {
        w.press("call-allow");
        assert!(
            w.host.calls().is_empty(),
            "the rights alone do not allow a new conversation"
        );
    }
    assert!(w.words("call-title").contains("Start a new one?"));
    assert!(
        w.words("call-folder").contains("/work/notes"),
        "with the same conditions"
    );
    w.press("call-close");
    assert!(w.host.calls().is_empty());
    w.call();
    if !agreed {
        w.press("call-allow");
    }
    w.press("call-new");
    let c = w.host.calls().remove(0);
    assert!(c.new_conversation);
    assert_eq!(c.agrees, !agreed);
}

#[test]
fn conditions_that_changed_meanwhile_are_shown_again() {
    let mut w = silent(Some(ready(true, true)), Lang::En);
    w.host.answer_calls(Err(CallError::Changed));
    // The window has not drawn the change yet.
    w.host.set_calling(Some(ready(true, true)));
    w.call();
    assert!(w.has("call-panel"), "it asks and does not start by itself");
    assert_eq!(w.host.calls().len(), 1);
}

#[rstest]
#[case::nobody_bound(Offer::Unknown, &["folio agent bind", PATH])]
#[case::no_program(Offer::Unfit(Unfit::Program(PROGRAM.into())), &[PROGRAM, "Install it"])]
#[case::no_folder(Offer::Unfit(Unfit::Directory("/gone".into())), &["/gone", "Bring it back"])]
#[case::limits(Offer::Unfit(Unfit::Limits("plan mode".into())), &["plan mode", "cannot be kept"])]
fn an_agent_that_cannot_be_started_says_why_and_leaves_the_way_by_hand(#[case] offer: Offer, #[case] want: &[&str]) {
    let mut w = silent(Some(offers(offer)), Lang::En);
    w.call();
    let why = w.words("call-why");
    assert!(want.iter().all(|p| why.contains(p)), "{why}");
    assert!(w.words("call-note").contains("copy the request"));
    assert!(!w.has("call-allow") && !w.has("call-new"));
    w.press("call-copy");
    let copied = w.rt.take_copy_request().map(|c| c.content().text().to_owned());
    assert!(copied.is_some_and(|c| c.contains(PATH)));
    assert!(w.host.calls().is_empty());
}

#[test]
fn the_run_shows_its_state_and_a_stop_and_hides_the_call() {
    let mut w = silent(Some(ready(true, true)), Lang::En);
    for (run, words, stops) in [
        (Run::Starting, "starting", true),
        (Run::Working, "working", true),
        (Run::Watching, "waits for new questions", true),
        (Run::Stopping, "stopping", false),
    ] {
        w.host.set_calling(Some(runs(run)));
        w.at(now() + 1);
        let line = w.words("agent-words");
        assert!(line.contains(words), "{run:?}: {line}");
        assert!(!w.has("call-agent") && !w.has(&at_question()), "{run:?}");
        assert!(!w.has("copy-request"), "{run:?}");
        assert_eq!(w.has("call-stop"), stops, "{run:?}");
    }
    w.host.set_calling(Some(runs(Run::Working)));
    w.at(now() + 1);
    w.press("call-stop");
    assert_eq!(w.host.stops(), 1);
    w.host.set_calling(Some(ready(true, true)));
    w.at(now() + 1);
    assert!(w.has("call-agent") && !w.has("call-stop"));
}

#[test]
fn a_window_opened_again_shows_the_run_also_after_done() {
    NOW.set(clock());
    let d = step(&doc(), Op::person(Kind::Done { at: clock() }));
    let host = MemoryHost::new(d, Policy::standalone()).with_document_path(PATH);
    host.set_calling(Some(runs(Run::Working)));
    let mut w = open(host.clone(), host, Lang::En);
    assert!(w.words("agent-words").contains("working") && w.has("call-stop"));
    w.host.set_calling(Some(ready(true, true)));
    w.at(now() + 200);
    assert!(
        !w.has("agent-line") && !w.has("call-agent"),
        "after Done nobody is called"
    );
}

#[rstest]
#[case::program(Failure::Program, &[PROGRAM, "Install it"])]
#[case::login(Failure::Login, &["Claude Code", "Sign in", PROGRAM])]
#[case::quota(Failure::Quota, &["limit", "Wait"])]
#[case::conversation(Failure::Conversation, &["start a new one"])]
#[case::limits(Failure::Limits, &["Update the agent"])]
#[case::changed(Failure::Changed, &["look and allow"])]
#[case::unanswered(Failure::Unanswered, &["did not handle everything"])]
#[case::lost(Failure::Lost, &["cut off", "in place"])]
#[case::other(Failure::Other(Some(7)), &["code 7"])]
fn a_failure_says_what_happened_what_to_do_and_can_be_tried_again(#[case] failure: Failure, #[case] want: &[&str]) {
    let there = failure != Failure::Conversation;
    let failed = Calling {
        failure: Some(failure),
        ..ready(true, there)
    };
    let mut w = silent(Some(failed), Lang::En);
    let line = w.words("agent-words");
    assert!(want.iter().all(|p| line.contains(p)), "{line}");
    assert_eq!(w.words("call-agent"), "Call again");
    assert!(w.has("copy-request"));
    w.call();
    assert_eq!(w.host.calls().len(), usize::from(there));
    assert_eq!(w.has("call-new"), !there);
}

#[rstest]
#[case::failed(CallError::Failed(Failure::Program), "Install it")]
#[case::other(CallError::Other("disk is full".into()), "disk is full")]
fn a_call_the_host_refuses_says_why(#[case] answer: CallError, #[case] want: &str) {
    let mut w = silent(Some(ready(true, true)), Lang::En);
    w.host.answer_calls(Err(answer));
    w.call();
    assert!(w.words("agent-words").contains(want), "{}", w.words("agent-words"));
    assert!(w.has("call-agent"));
}

#[rstest]
#[case(Lang::Ru, ["Позвать агента", "Разрешить и позвать", "Не запускать", "Остановить", "Позвать ещё раз"], "секреты")]
#[case(Lang::En, ["Call the agent", "Allow and call", "Do not start", "Stop", "Call again"], "secrets")]
#[case(Lang::Uk, ["Покликати агента", "Дозволити й покликати", "Не запускати", "Зупинити", "Покликати ще раз"], "секрети")]
fn the_words_are_in_the_persons_language(#[case] lang: Lang, #[case] want: [&str; 5], #[case] secrets: &str) {
    let mut w = silent(Some(ready(false, true)), lang);
    let first = w.words("call-agent");
    w.call();
    let (allow, deny) = (w.words("call-allow"), w.words("call-close"));
    assert!(w.words("call-secrets").contains(secrets));
    w.press("call-close");
    w.host.set_calling(Some(runs(Run::Working)));
    w.at(now() + 1);
    let stop = w.words("call-stop");
    w.host.set_calling(Some(Calling {
        failure: Some(Failure::Lost),
        ..ready(true, true)
    }));
    w.at(now() + 1);
    assert_eq!([first, allow, deny, stop, w.words("call-agent")], want);
}

/// A host as it was before calls: only the methods it had, and every field of what it gives.
struct Legacy(MemoryHost);

impl Host for Legacy {
    fn snapshot(&self) -> Snapshot {
        let s = self.0.snapshot();
        Snapshot {
            document: s.document,
            readiness: s.readiness,
            conflict: s.conflict,
            agent: AgentStatus {
                working: s.agent.working,
                last_seen: s.agent.last_seen,
                since: s.agent.since,
                stopped: s.agent.stopped,
                active: s.agent.active,
                asked: s.agent.asked,
                picks: s.agent.picks,
            },
        }
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.0.apply(op)
    }

    fn document_path(&self) -> Option<PathBuf> {
        self.0.document_path()
    }

    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }
}

#[test]
fn a_host_that_knows_no_calls_looks_and_works_as_before() {
    let shot = |calls: Option<Calling>, legacy: bool| {
        NOW.set(clock());
        let host = MemoryHost::new(doc(), Policy::standalone()).with_document_path(PATH);
        host.set_calling(calls);
        host.set_agent(|a| *a = polls(clock()));
        let mut w = match legacy {
            true => open(Legacy(host.clone()), host, Lang::En),
            false => open(host.clone(), host, Lang::En),
        };
        w.host.set_agent(|a| *a = polls(clock() + 130));
        w.at(clock() + 130);
        let keys =
            w.rt.elements()
                .iter()
                .filter_map(|e| Some((e.key.clone()?, e.rect)))
                .collect::<Vec<_>>();
        (keys, w)
    };
    let (old, mut w) = shot(None, true);
    assert!(old.iter().all(|(k, _)| !k.starts_with("call-")));
    assert!(!w.words("agent-words").is_empty(), "the line of before");
    w.press("copy-request");
    assert!(w.rt.take_copy_request().is_some());
    assert_eq!(old, shot(None, false).0, "a host with the methods that offers nothing");
    assert_ne!(old, shot(Some(ready(true, true)), false).0);

    let legacy = Legacy(w.host.clone());
    let call = Call {
        terms: terms(),
        agrees: true,
        new_conversation: false,
    };
    assert_eq!(legacy.calling(), None);
    assert_eq!(legacy.call_agent(&call), Err(CallError::Answering));
    assert_eq!(legacy.stop_agent(), Ok(()));
}
