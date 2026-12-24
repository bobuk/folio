//! What the person does on the page is what they do in the window: two copies of one document, one
//! under each, are the same after every act, with the same for the agent to read.

use folio::host::{self, DocFile, EventKind};
use folio_core::{Document, InstructionState, Kind, MessageKind, PartKind, Report, ReportOutcome, Thread, ThreadId};
use folio_ui::edit::Writes;

use crate::browser::{Browser, Person, Size, block, field, input, key};
use crate::common::window::Win;
use crate::example;
use crate::twins::{self, Twins, twins};
use crate::world::{agent, answer, ask, document, enter, events, everywhere, part, person, served, until, world};

fn put(f: &DocFile) {
    std::fs::write(&**f, example::text()).unwrap();
}

struct Pair {
    t: Twins,
    p: Person,
    w: Win,
}

impl Pair {
    /// The page is done with it, and nothing tells the copies apart.
    fn same(&mut self, what: &str) {
        let [window, device] = &self.t.files;
        until(what, || events(device).len() >= events(window).len());
        self.p.delivered();
        self.t.same(&self.w);
        println!("{} {}: {what}", self.p.browser.engine.name(), self.p.size.name());
    }

    fn both(&mut self, f: impl Fn(&DocFile)) {
        self.t.both(f);
        self.w.rt.update(|s, _| s.reload());
        self.w.rest();
    }

    /// The window's own act, by its state: it goes down the same path as a press.
    fn window(&mut self, kind: Kind) {
        self.w.rt.update(|s, _| assert!(s.op(kind, None)));
        self.w.rest();
    }

    fn device(&self) -> &DocFile {
        &self.t.files[1]
    }
}

fn pair(b: &Browser, size: Size, service: u16) -> Pair {
    let t = twins(put);
    let url = format!("127.0.0.1:{service}");
    drop(t.d.online_at(&format!("ws://{url}")));
    let p = b.person("reader", size, &format!("http://{url}/"));
    enter(&p, &t.d.share.invite(&t.files[1], t.d.now()).unwrap().code);
    let w = t.window();
    Pair { t, p, w }
}

pub fn the_same_as_in_the_window() {
    let (service, _wire) = served();
    everywhere(|b, size| one_after_another(pair(b, size, service.port)));
}

fn one_after_another(mut x: Pair) {
    // A choice, against the recommendation.
    x.w.rt.update(|s, _| s.pick("place", 1));
    x.w.rest();
    x.p.press(&block("place", &key("pick-1")));
    x.same("a choice");
    let d = document(x.device());
    assert_eq!(d.block("place").unwrap().content.decision().unwrap().chosen, Some(1));

    // An own answer.
    twins::write(&mut x.w, "food", Writes::Own, "Soup, in *one* pot");
    twins::save(&mut x.w);
    x.p.press(&block("food", &key("write-own")));
    x.p.send("own:food", "Soup, in *one* pot");
    x.same("an own answer");

    // A question on words with letters outside of ASCII and beyond 16 bits around them.
    let kind = ask(&x.t.files[0], "goal", Some("Łukasz and 李雷"), "Is the spelling right?");
    x.window(kind);
    let text = block("goal", ".text");
    x.p.ask_about(&text, ("Łukasz", "李雷"), "ask", "ask:goal", "Is the spelling right?");
    x.same("a question on words");
    // An instruction on words that are bold on the page and marked in the file.
    let mut kind = ask(
        &x.t.files[0],
        "goal",
        Some("outdoors for **one afternoon"),
        "Make it two.",
    );
    if let Kind::Ask { kind, .. } = &mut kind {
        *kind = MessageKind::Instruction;
    }
    x.window(kind);
    x.p.ask_about(
        &text,
        ("outdoors", "one afternoon"),
        "instruct",
        "ask:goal",
        "Make it two.",
    );
    x.same("an instruction on words");
    let d = document(x.device());
    let seen: Vec<char> = d.block("goal").unwrap().text().chars().collect();
    for (n, quote) in [(4, "Łukasz and 李雷"), (5, "outdoors for **one afternoon")] {
        let a = &thread(&d, n).anchor;
        assert_eq!(a.quote, quote);
        assert_eq!(seen[a.start..a.end].iter().collect::<String>(), quote);
    }

    parts(&mut x);
    talk(&mut x);
    done(&mut x);
    assert_eq!(x.p.errors(), [""; 0]);
}

/// Threads stand in the order of their blocks; their numbers say who came first.
fn thread(doc: &Document, n: u32) -> &Thread {
    let id = ThreadId::from_number(n);
    doc.threads.iter().find(|t| Some(&t.id) == id.as_ref()).unwrap()
}

/// Words in each part of a decision; its option keeps its identity.
fn parts(x: &mut Pair) {
    let option = |n: usize, inside: &str| block("food", &format!("{} {inside}", key(&format!("option-{n}"))));
    let all = [
        (
            PartKind::Question,
            None,
            block("food", ".question"),
            ("do", "eat"),
            "do we eat",
        ),
        (PartKind::OptionLabel, Some(1), option(1, ".label"), ("b", "b"), "b"),
        (
            PartKind::OptionText,
            Some(1),
            option(1, ".text"),
            ("the bakery", "station"),
            "the bakery near the station",
        ),
        (
            PartKind::Own,
            None,
            block("food", ".own .text"),
            ("in", "pot"),
            "in *one* pot",
        ),
        (
            PartKind::Reason,
            None,
            block("food", ".reason .text"),
            ("for all", "for all"),
            "for all",
        ),
    ];
    for (n, (kind, of, at, words, quote)) in all.into_iter().enumerate() {
        let text = format!("What is meant here? {n}");
        let ask = Kind::AskPart {
            thread: None,
            block: "food".into(),
            words: part(&x.t.files[0], "food", kind, of, quote),
            text: text.clone(),
            kind: MessageKind::Question,
        };
        x.window(ask);
        x.p.ask_about(&at, words, "ask", "ask:food", &text);
        x.same(&format!("a question on {kind:?}"));
        let doc = document(x.device());
        let anchor = &thread(&doc, 6 + n as u32).anchor;
        let got = anchor.part.as_ref().unwrap();
        assert_eq!((got.kind, anchor.quote.as_str()), (kind, quote));
        let id = of.map(|i| {
            doc.block("food").unwrap().content.decision().unwrap().options[i]
                .id
                .clone()
                .unwrap()
        });
        assert_eq!(got.option, id);
        x.p.sees_text(&block("food", ".thread .quote"), quote.trim_matches('*'));
    }
}

/// Both sides write in one thread, and each sees the other.
fn talk(x: &mut Pair) {
    x.both(|f| agent(f, answer(4, "Yes, as on its cover.")));
    x.p.sees_text(&block("goal", ".message"), "Yes, as on its cover.");
    let thread = ThreadId::from_number(4).unwrap();
    x.window(Kind::Reply {
        thread: thread.clone(),
        text: "Then print it so.".into(),
        kind: MessageKind::Instruction,
    });
    x.p.press(&format!("[data-thread={thread}] {}", key("reply")));
    let at = format!("reply:{thread}");
    x.p.fill(&input(&at), "Then print it so.");
    x.p.press(&field(&at, &key("kind-instruction")));
    x.p.press(&field(&at, &key("send")));
    x.same("a reply that is an instruction");
    let report = Kind::Report {
        message: format!("{thread}.3").parse().unwrap(),
        activation: 1,
        report: Report {
            outcome: ReportOutcome::Completed,
            text: "It is on the list.".into(),
        },
    };
    x.both(|f| agent(f, report.clone()));
    x.p.sees_text(&block("goal", ".report"), "It is on the list.");
    // And somebody at the computer writes in the window of this very document.
    let whole = ask(x.device(), "bring", None, "Who has a second can?");
    x.both(|f| person(f, whole.clone()));
    x.p.sees_text(&block("bring", ".message"), "Who has a second can?");
    x.same("what others wrote");
}

fn done(x: &mut Pair) {
    for id in ["invitation", "rain"] {
        x.w.rt.update(move |s, _| s.pick(id, 0));
        x.w.rest();
        x.p.press(&block(id, &key("pick-0")));
    }
    x.same("the last choices");
    x.w.rt.update(|s, _| s.done());
    x.w.rest();
    x.p.press_key("done");
    x.p.sees_state(&format!("{}[data-state=done]", key("holds")));
    x.same("done");
    assert!(
        !x.p.has(&format!("{}:enabled", key("pick-0"))),
        "nothing can be changed now"
    );
    let all = events(x.device());
    assert_eq!(all.iter().filter(|e| e.event == EventKind::Done).count(), 1);

    // The instructions of the page are in the outcome, those done with what came of them.
    let result = host::document(x.device()).unwrap();
    let state = |n: u32, message: usize| {
        let m = &thread(&result, n).messages[message];
        m.activations.last().unwrap().state()
    };
    assert_eq!(state(5, 0), InstructionState::Open);
    assert_eq!(state(4, 2), InstructionState::Completed);
    let out = crate::common::folio(x.device().parent().unwrap(), &["result", "plan.md", "--json"], None);
    assert!(
        out.out.contains("Make it two.") && out.out.contains("It is on the list."),
        "{}",
        out.out
    );
}

/// The open field takes the words picked now and the kind of the button pressed for them: its own
/// buttons, its label and what is sent say the same, and what is typed stays.
pub fn an_open_field_shows_the_kind_it_sends() {
    let w = world();
    everywhere(|b, size| {
        let name = format!("{}-{}.md", b.engine.name(), size.name());
        let doc = w.shared(&name, &example::text());
        let p = w.reader(b, "reader", size, &name);
        let at = "ask:goal";
        let shows = |kind: &str, label: &str| {
            for k in ["question", "instruction"] {
                let pressed = p.attribute(&field(at, &key(&format!("kind-{k}"))), "aria-pressed");
                assert_eq!(pressed, (k == kind).to_string(), "{k} while it is a {kind}");
            }
            assert_eq!(p.attribute(&input(at), "aria-label"), label);
        };
        let ways = [
            ("ask", ["question", "instruction"], "instruct", MessageKind::Instruction),
            ("instruct", ["instruction", "question"], "ask", MessageKind::Question),
        ];
        for (n, (first, [was, now], then, sent)) in ways.into_iter().enumerate() {
            let label = |kind: &str| if kind == "question" { "Question" } else { "Instruction" };
            let text = block("goal", ".text");
            p.select(&text, "outdoors", "outdoors");
            p.press_key(first);
            shows(was, label(was));
            let words = format!("About the place, {n}");
            p.fill(&input(at), &words);
            p.written(at);
            // The buttons of the field itself, there and back.
            p.press(&field(at, &key(&format!("kind-{now}"))));
            shows(now, label(now));
            p.press(&field(at, &key(&format!("kind-{was}"))));
            shows(was, label(was));

            p.select(&text, "Łukasz", "李雷");
            p.press_key(then);
            p.sees_text(&field(at, &key("quote")), "Łukasz and 李雷");
            shows(now, label(now));
            assert_eq!(p.value(&input(at)), words);
            p.press(&field(at, &key("send")));
            p.no_more(&input(at));
            let there = || document(&doc).threads.iter().any(|t| t.messages[0].text == words);
            until("it is in the document", there);
            let all = document(&doc);
            let t = all.threads.iter().find(|t| t.messages[0].text == words).unwrap();
            assert_eq!(
                (t.messages[0].kind.unwrap(), t.anchor.quote.as_str()),
                (sent, "Łukasz and 李雷")
            );
            p.delivered();
        }
        assert_eq!(p.errors(), [""; 0]);
    });
}
