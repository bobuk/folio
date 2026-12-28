//! What the person did is kept until folio has it, and folio gets it once and in its order.

use folio::host::share::helper::Link;
use serde_json::{Value, json};

use crate::browser::{Browser, Engine, Person, Size, block, field, input, key};
use crate::computer::kill;
use crate::example;
use crate::world::{agent, answer, document, engines, names, read, retext, until, world};

fn actions(kept: &Value) -> Vec<(String, String, String)> {
    let all = kept["actions"].as_array().unwrap().iter();
    let text = |v: &Value| v.as_str().unwrap().to_string();
    all.map(|a| (text(&a["id"]), text(&a["state"]), a["op"].to_string()))
        .collect()
}

/// The page itself is kept too, so it opens with no connection.
fn without_connection(p: &Person) {
    p.installed();
    p.route("cut");
    p.offline();
}

pub fn reopened_with_no_connection() {
    let w = world();
    engines(|b, size| {
        let (one, two) = (format!("{}-1.md", b.engine.name()), format!("{}-2.md", b.engine.name()));
        let docs = [&one, &two].map(|n| w.shared(n, &example::text()));
        let ids = docs.each_ref().map(|d| w.id(d));
        let p = w.reader(b, "reader", size, &one);
        // The same browser gets the other document with a code of its own.
        p.press_key("home");
        w.enter(&p, &two);
        assert_eq!(p.kept()["documents"].as_array().unwrap().len(), 2);
        without_connection(&p);

        p.choose("food", 1);
        p.press(&block("bring", &key("ask-block")));
        p.fill(&input("ask:bring"), "Not finished yet");
        p.written("ask:bring");
        p.waiting(1);
        p.press_key("home");
        p.press(&format!("[data-document=\"{}\"]", ids[0]));
        p.sees(&block("goal", ".text"));
        assert!(!p.has(&input("ask:bring")), "the words are of the other document");
        p.waiting(0);
        p.choose("place", 2);
        p.ask_about(
            &block("goal", ".text"),
            ("Zoë", "Łukasz"),
            "instruct",
            "ask:goal",
            "Use one spelling.",
        );
        p.waiting(2);

        // Everything is there again, and says that it did not leave.
        p.reload();
        p.sees_text(&block("goal", ".unsent"), "Use one spelling.");
        p.sees_text(&block("goal", ".unsent"), "not sent yet");
        p.sees_text(&block("place", &key("option-2")), "not sent yet");
        assert_eq!(p.attribute(&block("place", &key("pick-2")), "aria-checked"), "true");
        p.offline();
        p.sees_text(&key("link"), "No connection");
        p.sees_text(&key("link"), "Not delivered yet: 2");
        p.shot("offline", false);
        p.press_key("home");
        p.sees_text(&format!("[data-document=\"{}\"]", ids[1]), "Not delivered yet: 1");
        for d in &docs {
            assert_eq!(names(d), [""; 0], "nothing went");
        }

        // Back: each document gets its own, in the order it was done, also the one not on the screen.
        p.route("open");
        until("both queues are with folio", || {
            names(&docs[0]).len() == 2 && names(&docs[1]).len() == 1
        });
        assert_eq!(
            (names(&docs[0]), names(&docs[1])),
            (vec!["pick".into(), "instruction".into()], vec!["pick".into()])
        );
        let now = document(&docs[0]);
        assert_eq!(now.threads.last().unwrap().messages.len(), 2);
        assert!(now.threads.iter().any(|t| t.anchor.quote == "Zoë, Łukasz"));
        p.press(&format!("[data-document=\"{}\"]", ids[1]));
        p.delivered();
        assert_eq!(p.value(&input("ask:bring")), "Not finished yet");
        p.press(&field("ask:bring", &key("send")));
        until("it is asked", || names(&docs[1]).len() == 2);
        p.keeps("the queue is empty", |k| {
            k["actions"] == json!([]) && k["drafts"] == json!([])
        });
        assert_eq!(p.errors(), [""; 0]);
    });
}

/// folio did it and its answer never came: the page asks what became of it, with the same id.
pub fn an_answer_that_was_lost() {
    let w = world();
    engines(|b, size| {
        let name = format!("{}.md", b.engine.name());
        let doc = w.shared(&name, &example::text());
        let p = w.reader(b, "reader", size, &name);
        p.installed();
        // Neither the reload nor the connection makes a second one of it.
        for (n, reload) in [false, true].into_iter().enumerate() {
            let done = 2 * n;
            p.press(&block("bring", &key("ask-block")));
            p.hold_the_answer();
            p.send("ask:bring", &format!("Who brings salt? {n}"));
            until("folio did it", || names(&doc).len() == done + 1);
            p.held();
            let sent = actions(&p.keeps("it is sent", |k| k["actions"][0]["state"] == "sent"));
            // More, that can only go after it.
            p.choose("rain", n);
            p.waiting(2);
            p.route("cut");
            p.offline();
            if reload {
                p.reload();
                p.sees_text(&block("bring", ".unsent"), "Who brings salt? 1");
            }
            let still = actions(&p.kept());
            assert_eq!(still[0], sent[0], "its id and its words stay");
            p.route("open");
            until("the rest came", || names(&doc).len() == done + 2);
            p.delivered();
            assert_eq!(names(&doc)[done..], ["question", "pick"], "once, and in order");
        }
        assert_eq!(read(&doc).matches("Who brings salt? 0").count(), 1);
        assert_eq!(p.count(&block("bring", ".message")), 2);
    });
}

/// The connection goes when the act is on its way out, and when nothing has left yet.
pub fn a_connection_that_goes_before_it_leaves() {
    let w = world();
    engines(|b, size| {
        let name = format!("{}.md", b.engine.name());
        let doc = w.shared(&name, &example::text());
        let p = w.reader(b, "reader", size, &name);
        p.route("hold-calls");
        p.choose("food", 2);
        p.held();
        p.waiting(1);
        p.route("cut");
        p.offline();
        assert_eq!(names(&doc), [""; 0]);
        let before = actions(&p.kept());
        p.route("open");
        until("it came", || names(&doc) == ["pick"]);
        p.delivered();
        assert_eq!(before.len(), 1);
        assert_eq!(
            document(&doc).block("food").unwrap().content.decision().unwrap().chosen,
            Some(2)
        );
    });
}

pub fn a_connection_that_goes_while_the_person_types() {
    let w = world();
    engines(|b, size| {
        let name = format!("{}.md", b.engine.name());
        let doc = w.shared(&name, &example::text());
        let p = w.reader(b, "reader", size, &name);
        p.installed();
        p.press(&format!("[data-thread=t0001] {}", key("reply")));
        p.press(&input("reply:t0001"));
        p.type_text("And those ");
        p.route("cut");
        p.type_text("who live ");
        p.offline();
        p.type_text("far away?");
        p.written("reply:t0001");
        p.reload();
        assert_eq!(p.value(&input("reply:t0001")), "And those who live far away?");
        p.press(&field("reply:t0001", &key("send")));
        p.waiting(1);
        // The agent goes on meanwhile; the reply stands after what it did not see.
        agent(&doc, answer(1, "Trains go every hour."));
        p.route("open");
        until("it came", || document(&doc).threads[0].messages.len() == 4);
        p.sees_text("[data-thread=t0001] .message", "Trains go every hour.");
        p.delivered();
        assert_eq!(
            document(&doc).threads[0].messages[3].text,
            "And those who live far away?"
        );
    });
}

/// Two tabs of one browser are one person: one queue, one delivery.
pub fn two_tabs() {
    let w = world();
    engines(|b, size| {
        let name = format!("{}.md", b.engine.name());
        let doc = w.shared(&name, &example::text());
        let one = w.reader(b, "reader", size, &name);
        let two = one.other_tab("second", &format!("{}#{}", w.url, w.id(&doc)));
        two.online();
        two.installed();
        one.route("cut");
        one.offline();
        two.offline();
        one.choose("place", 0);
        two.waiting(1);
        assert_eq!(two.attribute(&block("place", &key("pick-0")), "aria-checked"), "true");
        two.press(&block("bring", &key("ask-block")));
        two.fill(&input("ask:bring"), "Two cans?");
        two.written("ask:bring");
        one.sees(&input("ask:bring"));
        two.press(&field("ask:bring", &key("send")));
        one.no_more(&input("ask:bring"));
        one.choose("food", 0);
        two.waiting(3);
        one.route("open");
        until("all came", || names(&doc).len() == 3);
        one.delivered();
        two.delivered();
        assert_eq!(names(&doc), ["pick", "question", "pick"]);
        // Closing one leaves the other at work.
        one.tell("close", json!({}));
        two.choose("rain", 0);
        until("the tab that is left delivers", || names(&doc).len() == 4);
        assert_eq!(two.errors(), [""; 0]);
    });
}

/// The disk takes nothing: the words stay on the screen and the page says that they are not kept.
pub fn a_browser_that_keeps_nothing() {
    let w = world();
    engines(|b, size| {
        let name = format!("{}.md", b.engine.name());
        let doc = w.shared(&name, &example::text());
        let p = w.reader(b, "reader", size, &name);
        p.press(&block("bring", &key("ask-block")));
        p.fill(&input("ask:bring"), "This is kept");
        p.written("ask:bring");
        p.tell("disk", json!({ "full": true }));
        p.fill(&input("ask:bring"), "This is not");
        p.sees_text(&field("ask:bring", "[data-state=failed]"), "did not keep it");
        p.press(&field("ask:bring", &key("send")));
        p.sees(&field("ask:bring", "[data-state=failed]"));
        assert_eq!(p.value(&input("ask:bring")), "This is not");
        p.choose("place", 0);
        p.sees_text(&key("storage"), "did not keep it");
        p.shot("not-kept", false);
        assert_eq!(p.count(&block("place", "[aria-checked=true]")), 0, "nothing looks done");
        // What folio sends is shown, though it is not kept either.
        retext(&doc, "after", "three days", "two days");
        p.sees_text(&block("after", ".text"), "two days");
        p.sees(&key("storage"));
        assert_eq!(p.value(&input("ask:bring")), "This is not");
        assert_eq!(names(&doc), [""; 0], "what is not kept is not sent");
        let kept = p.kept();
        assert_eq!(kept["drafts"][0]["text"], "This is kept");
        assert_eq!(kept["actions"], json!([]));

        p.tell("disk", json!({ "full": false }));
        p.fill(&input("ask:bring"), "This is kept again");
        p.written("ask:bring");
        p.press(&field("ask:bring", &key("send")));
        until("it is asked", || names(&doc) == ["question"]);
    });
}

/// The network goes and no browser is told, as when a phone leaves its Wi-Fi: the page finds out by
/// itself, keeps what the person does, and goes on when the way is there again.
pub fn a_connection_that_goes_with_no_word() {
    let w = world();
    engines(|b, size| {
        let name = format!("{}.md", b.engine.name());
        let doc = w.shared(&name, &example::text());
        let p = w.reader(b, "reader", size, &name);
        p.route("silent");
        p.offline();
        p.choose("food", 2);
        p.waiting(1);
        assert_eq!(names(&doc), [""; 0]);
        p.route("open");
        until("it came", || names(&doc) == ["pick"]);
        p.delivered();
    });
}

/// A computer that sleeps, or a helper that ended, says nothing about rights.
pub fn a_computer_that_is_away() {
    let w = world();
    let doc = w.shared("picnic.md", &example::text());
    let b = Browser::start(Engine::WebKit);
    let p = w.reader(&b, "reader", Size::Narrow, "picnic.md");
    kill(w.computer.record().unwrap().pid);
    w.computer.stopped();
    p.offline();
    p.choose("rain", 2);
    p.waiting(1);
    p.reload();
    p.waiting(1);
    p.sees_text(&block("goal", ".text"), "Twelve people");
    w.computer.share.ensure().unwrap();
    w.computer.linked(Link::Connected);
    until("it came", || names(&doc) == ["pick"]);
    p.delivered();
}
