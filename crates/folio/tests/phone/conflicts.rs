//! What the person did with no connection meets a document that changed: nothing of theirs lands
//! on words they did not see, and Done finishes only what they saw.

use folio_core::{Content, Kind};
use serde_json::{Value, json};

use crate::browser::{Browser, Person, Size, block, field, input, key};
use crate::example;
use crate::world::{
    World, agent, answer, document, engines, events, names, person, pick, retext, revise, until, world,
};
use folio::host::DocFile;

pub fn held(what: &str) -> String {
    format!("[data-held={what}]")
}

pub fn queue(p: &Person) -> Vec<Value> {
    p.kept()["actions"].as_array().unwrap().clone()
}

/// Somebody who reads their own document.
pub fn reads(w: &World, b: &Browser, size: Size) -> (DocFile, Person) {
    let name = format!("{}.md", b.engine.name());
    let doc = w.shared(&name, &example::text());
    let p = w.reader(b, "reader", size, &name);
    (doc, p)
}

pub fn away(p: &Person) {
    p.route("cut");
    p.offline();
}

pub fn back(p: &Person) {
    p.route("open");
    p.online();
}

pub fn chosen(doc: &DocFile, id: &str) -> (Option<usize>, Option<String>) {
    let doc = document(doc);
    let d = doc.block(id).unwrap().content.decision().unwrap();
    (d.chosen, d.own.clone())
}

pub fn a_choice_on_a_changed_decision() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        away(&p);
        p.choose("place", 1);
        // Input that comes after it waits behind it and is not lost.
        p.press(&block("bring", &key("ask-block")));
        p.send("ask:bring", "Is there a tap?");
        p.choose("food", 0);
        p.waiting(3);
        retext(&doc, "place", "By the boathouse", "On the island, by ferry");
        back(&p);
        // Both are on the page: what it says now, and what the person had chosen.
        p.sees_text(&block("place", &held("pick")), "By the boathouse");
        p.sees_text(&block("place", &key("option-1")), "On the island, by ferry");
        p.sees_text(&key("holds"), "needs a new decision");
        p.shot("changed-choice", false);
        assert_eq!(names(&doc), [""; 0], "nothing of it went out");
        assert_eq!(chosen(&doc, "place"), (None, None));
        assert_eq!(queue(&p).len(), 3);
        assert!(!p.enabled(&key("done")));
        // A reload changes nothing of that: it is not chosen for them.
        p.reload();
        p.sees(&block("place", &held("pick")));
        p.online();
        assert_eq!(names(&doc), [""; 0]);

        p.choose("place", 1);
        until("all three came", || names(&doc).len() == 3);
        p.delivered();
        p.no_more(&held("pick"));
        assert_eq!(names(&doc), ["pick", "question", "pick"], "in the order of the person");
        assert_eq!(chosen(&doc, "place"), (Some(1), None));
    });
}

pub fn an_own_answer_on_a_changed_decision() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        away(&p);
        p.press(&block("food", &key("write-own")));
        p.send("own:food", "Pancakes for all");
        let old = queue(&p)[0].clone();
        // Somebody chose at the computer meanwhile.
        person(&doc, pick("food", 2));
        back(&p);
        p.sees_text(&block("food", &held("own")), "Pancakes for all");
        assert_eq!(p.attribute(&block("food", &key("pick-2")), "aria-checked"), "true");
        assert_eq!(names(&doc), ["pick"]);
        let kept = queue(&p)[0].clone();
        assert_eq!(
            (&kept["id"], &kept["op"]),
            (&old["id"], &old["op"]),
            "never aimed anew by itself"
        );
        assert_eq!(kept["state"], "stuck");
        // One more change while they think: the button is about what they see then.
        p.route("hold-calls");
        p.press(&block("food", &key("own-again")));
        p.held();
        let new = queue(&p)[0].clone();
        assert_ne!(new["id"], old["id"]);
        assert_ne!(new["op"]["base"], old["op"]["base"]);
        assert_eq!(new["op"]["text"], old["op"]["text"]);
        p.route("open");
        until("it came", || names(&doc) == ["pick", "pick"]);
        assert_eq!(chosen(&doc, "food").1.as_deref(), Some("Pancakes for all"));
        // Or it is given up, and nothing goes.
        p.delivered();
        away(&p);
        p.choose("rain", 0);
        retext(&doc, "rain", "What happens when it rains?", "What happens in a storm?");
        back(&p);
        p.press(&block("rain", &format!("{} {}", held("pick"), key("drop"))));
        p.delivered();
        assert_eq!(chosen(&doc, "rain"), (None, None));
    });
}

pub fn an_answer_that_is_written_while_the_decision_changes() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        p.press(&block("food", &key("write-own")));
        p.fill(&input("own:food"), "Everything but nuts");
        p.written("own:food");
        retext(&doc, "food", "What do we eat?", "What does the club pay for?");
        p.sees(&field("own:food", &key("confirm")));
        assert_eq!(p.value(&input("own:food")), "Everything but nuts");
        assert!(
            !p.enabled(&field("own:food", &key("send"))),
            "not before they say that it fits"
        );
        p.press(&field("own:food", &key("confirm")));
        p.press(&field("own:food", &key("send")));
        until("it came", || names(&doc) == ["pick"]);
        assert_eq!(chosen(&doc, "food").1.as_deref(), Some("Everything but nuts"));
    });
}

pub fn words_that_are_not_certain_any_more() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        let bring = block("bring", ".text");
        away(&p);
        p.ask_about(
            &bring,
            ("two water cans", "two water cans"),
            "ask",
            "ask:bring",
            "Are two enough?",
        );
        p.ask_about(
            &block("after", ".text"),
            ("the sign", "its shelf"),
            "instruct",
            "ask:after",
            "Name the shelf.",
        );
        p.ask_about(
            &block("food", &format!("{} .text", key("option-1"))),
            ("the bakery", "the bakery"),
            "ask",
            "ask:food",
            "Which bakery?",
        );
        p.waiting(3);
        // One is gone; one is there twice with nothing left around it; one is in an option that changed.
        retext(&doc, "bring", "two water cans", "a barrel");
        revise(&doc, "after", |c| {
            *c = Content::Text {
                text: "Then the sign goes back to its shelf now. Later the sign goes back to its shelf too.".into(),
            }
        });
        retext(
            &doc,
            "food",
            "One order from the bakery near the station",
            "One order from the market",
        );
        back(&p);
        p.sees_text(&block("bring", &held("ask")), "two water cans");
        p.sees_text(&block("bring", &held("ask")), "Are two enough?");
        assert_eq!(
            document(&doc).threads.len(),
            3,
            "no question about the whole block in its place"
        );

        p.select(&bring, "a barrel", "a barrel");
        p.press_key("put");
        // The next of the queue meets its own conflict.
        p.sees_text(&block("after", &held("ask")), "Name the shelf.");
        until("the first came", || document(&doc).threads.len() == 4);
        p.select(&block("after", ".text"), "Later the sign", "the sign");
        p.press_key("put");
        p.sees_text(&block("food", &held("ask_part")), "Which bakery?");
        p.select(
            &block("food", &format!("{} .text", key("option-1"))),
            "the market",
            "the market",
        );
        p.press_key("put");
        until("all came", || document(&doc).threads.len() == 6);
        p.delivered();
        assert_eq!(names(&doc), ["question", "instruction", "question"]);
        let doc = document(&doc);
        let quote = |id: &str| {
            let t = doc.threads.iter().find(|t| t.id.to_string() == id).unwrap();
            (t.anchor.block.clone(), t.anchor.quote.clone())
        };
        assert_eq!(quote("t0004"), ("bring".into(), "a barrel".into()));
        assert_eq!(quote("t0005"), ("after".into(), "Later the sign".into()));
        assert_eq!(quote("t0006"), ("food".into(), "the market".into()));
        assert_eq!(p.errors(), [""; 0]);
    });
}

/// Words that only moved are still certain: they are asked about at their new place.
pub fn words_that_moved() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        away(&p);
        p.ask_about(
            &block("bring", ".text"),
            ("two water cans", "two water cans"),
            "ask",
            "ask:bring",
            "Are two enough?",
        );
        retext(&doc, "bring", "Each person", "This time each person");
        back(&p);
        until("it came", || document(&doc).threads.len() == 4);
        p.delivered();
        let now = document(&doc);
        let t = now.threads.iter().find(|t| t.anchor.block == "bring").unwrap();
        assert_eq!(t.anchor.quote, "two water cans");
        let text: Vec<char> = now.block("bring").unwrap().text().chars().collect();
        assert_eq!(
            text[t.anchor.start..t.anchor.end].iter().collect::<String>(),
            "two water cans"
        );
    });
}

/// Everything is answered, and Done is pressed, with no connection.
fn finishes(p: &Person) {
    for (id, n) in [("place", 0), ("food", 1), ("invitation", 0), ("rain", 1)] {
        p.choose(id, n);
    }
    p.waiting(4);
    p.press_key("done");
    p.waiting(5);
    p.sees_text(&key("holds"), "Done goes to the computer when the connection is back");
}

pub fn done_waits_for_what_came_before() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        assert!(!p.enabled(&key("done")), "folio's readiness holds it");
        away(&p);
        finishes(&p);
        back(&p);
        p.sees_state(&format!("{}[data-state=done]", key("holds")));
        assert_eq!(names(&doc), ["pick", "pick", "pick", "pick", "done"]);
        assert!(document(&doc).done());
        p.delivered();
        p.shot("done", false);
    });
}

pub fn done_does_not_pass_a_conflict() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        // A choice before it is held.
        away(&p);
        finishes(&p);
        retext(&doc, "food", "Only fruit and drinks", "Only drinks");
        back(&p);
        p.sees(&block("food", &held("pick")));
        assert_eq!(names(&doc), ["pick"]);
        p.choose("food", 2);
        // The person pressed Done on other words: it does not go by itself after the new choice.
        p.delivered();
        p.sees(&format!("{}:enabled", key("done")));
        assert_eq!(names(&doc), ["pick", "pick", "pick", "pick"]);
        assert!(!document(&doc).done());
        p.press_key("done");
        p.sees_state(&format!("{}[data-state=done]", key("holds")));
        assert_eq!(names(&doc).iter().filter(|n| *n == "done").count(), 1);
    });
}

pub fn done_does_not_finish_a_decision_nobody_saw() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        for (id, n) in [("place", 0), ("food", 1), ("invitation", 0), ("rain", 1)] {
            p.choose(id, n);
        }
        until("they came", || names(&doc).len() == 4);
        p.delivered();
        p.sees(&format!("{}:enabled", key("done")));
        away(&p);
        p.press_key("done");
        // Somebody chooses another option: it holds nothing, but it is not what the person saw.
        person(&doc, pick("rain", 2));
        back(&p);
        p.sees_text(&held("done"), "a decision changed");
        assert!(!document(&doc).done());
        assert_eq!(p.attribute(&block("rain", &key("pick-2")), "aria-checked"), "true");
        // Work of the agent on a text does not stop it.
        away(&p);
        p.press_key("done");
        agent(&doc, answer(1, "One more word."));
        back(&p);
        p.sees_state(&format!("{}[data-state=done]", key("holds")));
        assert_eq!(names(&doc).iter().filter(|n| *n == "done").count(), 1);
    });
}

/// folio finished it and the answer was lost: the page asks, and does not finish it twice.
pub fn done_again_is_the_same_done() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        for id in ["place", "food", "invitation", "rain"] {
            person(&doc, pick(id, 0));
        }
        p.sees(&format!("{}:enabled", key("done")));
        p.installed();
        p.hold_the_answer();
        p.press_key("done");
        until("it is finished", || document(&doc).done());
        p.held();
        away(&p);
        p.reload();
        let sent = p.keeps("it is sent", |k| k["actions"][0]["state"] == "sent");
        assert_eq!(sent["actions"][0]["op"]["do"], "done");
        // The person opens it again at the computer: the old Done is not a new one.
        person(&doc, Kind::Reopen);
        back(&p);
        p.delivered();
        p.keeps("the answer is known", |k| k["actions"] == json!([]));
        assert!(!document(&doc).done());
        let all: Vec<_> = events(&doc).iter().map(|e| e.event).collect();
        assert_eq!(all.iter().filter(|e| **e == folio::host::EventKind::Done).count(), 1);
    });
}
