//! What the page shows and how it is used on a narrow and a wide window.

use serde_json::{Value, json};

use crate::browser::{Person, Size, block, field, input, key};
use crate::example;
use crate::world::{agent, answer, ask, document, everywhere, names, person, pick, read, retext, until, world};

/// More of what does not fit: a wide table, a long line of code and a long word.
fn wide() -> String {
    let word = "donaudampfschifffahrt".repeat(8);
    let row = |c: &str| format!("|{}\n", format!(" {c} |").repeat(14));
    let table = [row("a long cell"), row("---"), row("words")].concat();
    format!(
        "{}\n## Wide {{#wide}}\n\n{table}\n```\n{}\n```\n\n{word}\n\nA [link](https://example.com/{word}) and `{word}`.\n",
        example::text(),
        "let line = 1; ".repeat(30)
    )
}

/// Nothing is wider than the window, and everything to press is large enough for a finger.
fn fits(p: &Person, what: &str) -> Value {
    let m = p.measure();
    let who = format!("{:?} {:?}, {what}: {m}", p.browser.engine, p.size);
    assert_eq!(m["overflow"], 0, "{who}");
    assert_eq!(m["small"], json!([]), "{who}");
    m
}

pub fn everything_is_shown() {
    let w = world();
    let doc = w.shared("picnic.md", &wide());
    person(&doc, pick("rain", 1));
    everywhere(|b, size| {
        let mut colours = Vec::new();
        for scheme in ["light", "dark"] {
            let p = b.person_with(scheme, size, &w.url, json!({ "scheme": scheme }));
            fits(&p, "the form for a code");
            p.shot(&format!("pair-{scheme}"), false);
            w.enter(&p, "picnic.md");
            let m = fits(&p, "the document");
            colours.push((m["background"].clone(), m["color"].clone()));
            // One column with the controls under the thumb, or beside the text.
            let (reading, bar) = (&m["reading"], &m["bar"]);
            let at = |v: &Value, side: &str| v[side].as_f64().unwrap();
            match size {
                Size::Narrow => {
                    assert_eq!((at(bar, "left"), at(bar, "right")), (0.0, m["width"].as_f64().unwrap()));
                    assert_eq!(at(bar, "bottom"), m["height"].as_f64().unwrap(), "{m}");
                    assert!(at(bar, "height") < 200.0, "it leaves the page to read: {m}");
                }
                Size::Wide => assert!(at(bar, "left") >= at(reading, "right") && at(bar, "top") < 100.0, "{m}"),
            }
            shows(&p);
            p.press_key("next");
            p.sees(&key("holds"));
            p.shot(&format!("page-{scheme}"), false);
            p.press(&block("bring", &key("ask-block")));
            p.sees(&input("ask:bring"));
            fits(&p, "a field");
            p.select(&block("goal", ".text"), "Twelve", "people");
            p.sees(&key("chosen"));
            fits(&p, "words are selected");
            p.shot(&format!("words-{scheme}"), false);
            p.press_key("clear");
            p.no_more(&key("chosen"));
            p.press_key("home");
            p.sees(&key("documents"));
            fits(&p, "the list");
            assert_eq!(p.errors(), [""; 0]);
        }
        assert_ne!(colours[0], colours[1], "each theme has its colours");
    });
}

fn shows(p: &Person) {
    let sees = |at: &str, text: &str| p.sees_text(at, text);
    sees(&key("tldr"), "Say where we meet");
    sees(&block("goal", ".message"), "so a week is enough");
    sees(&block("goal", ".report"), "The sign is a yellow book on a pole.");
    sees(&block("place", ".thread .quote"), "no roof");
    // The agent's recommendation, the person's choice, an own answer, and what waits.
    sees(&block("rain", &key("option-1")), "recommended");
    sees(&block("rain", &key("option-1")), "you chose");
    assert_eq!(p.attribute(&block("rain", &key("pick-1")), "aria-checked"), "true");
    assert_eq!(p.attribute(&block("rain", &key("pick-0")), "aria-checked"), "false");
    sees(
        &block("hour", &key("own")),
        "At three, when the shade reaches the bandstand",
    );
    sees(&block("place", ".badge"), "Waits for you");
    assert!(!p.text("[data-block=rain]").contains("Waits for you"));
    let holds = p.text(&key("holds"));
    for name in ["Meeting place", "Food", "Invitation"] {
        assert!(holds.contains(name), "{holds}");
    }
    assert!(!holds.contains("Rain") && !p.enabled(&key("done")), "{holds}");
    assert!(p.has(&block("afternoon", "table")) && p.has(&block("wide", "pre code")));
}

pub fn next_goes_around_and_chooses_nothing() {
    let w = world();
    let doc = w.shared("picnic.md", &example::text());
    let before = read(&doc);
    everywhere(|b, size| {
        let p = w.reader(b, "reader", size, "picnic.md");
        for (n, id) in ["place", "food", "invitation", "rain", "place", "food"]
            .iter()
            .enumerate()
        {
            p.press_key("next");
            p.tell("focused", json!({ "at": block(id, "h2") }));
            let (top, m) = (p.top(&format!("[data-block={id}]")), p.measure());
            assert!((0.0..200.0).contains(&top), "{n}: {id} is at {top}");
            assert!(m["scroll"].as_f64().unwrap() > 0.0);
        }
        // From where the person reads, when they went on by themselves.
        p.scroll(0.0);
        p.press_key("next");
        p.tell("focused", json!({ "at": block("place", "h2") }));
        assert_eq!(p.kept()["actions"], json!([]));
        assert_eq!(p.count("[data-block=place] [aria-checked=true]"), 0);
    });
    assert_eq!(read(&doc), before);
    assert_eq!(names(&doc), [""; 0]);
}

/// How far a place may move: less than a pixel of the screen and its rounding.
const STILL: f64 = 2.0;

pub fn an_update_moves_nothing_and_takes_no_words() {
    let w = world();
    everywhere(|b, size| {
        let name = format!("{}-{}.md", b.engine.name(), size.name());
        let doc = w.shared(&name, &example::text());
        let p = w.reader(b, "reader", size, &name);
        // Reads far below what changes.
        p.scroll(p.top("[data-block=hour]") - 40.0);
        let top = p.top(&block("hour", ".question"));
        let more =
            "one afternoon**. They bring friends, and every friend brings one more book for the box at the bandstand";
        retext(&doc, "goal", "one afternoon**", more);
        p.sees_text(&block("goal", ".text"), "every friend brings one more book");
        assert!(
            (p.top(&block("hour", ".question")) - top).abs() < STILL,
            "{:?} {size:?}",
            b.engine
        );

        // Reads in the middle of a block that gets a discussion below, and one above.
        p.scroll(p.measure()["scroll"].as_f64().unwrap() + p.top(&block("food", ".question")) - 5.0);
        let top = p.top(&block("food", ".question"));
        person(&doc, ask(&doc, "food", None, "Who cannot eat nuts?"));
        person(&doc, ask(&doc, "goal", None, "Who are the twelve?"));
        p.sees_text(&block("goal", ".message"), "Who are the twelve?");
        p.sees_text(&block("food", ".message"), "Who cannot eat nuts?");
        assert!(
            (p.top(&block("food", ".question")) - top).abs() < STILL,
            "{:?} {size:?}",
            b.engine
        );

        // Writes, while the agent answers and rewrites.
        p.press(&block("bring", &key("ask-block")));
        p.press(&input("ask:bring"));
        p.type_text("Half a sen");
        let top = p.top(&input("ask:bring"));
        agent(&doc, answer(5, "Twelve who read the last book."));
        retext(&doc, "goal", "outdoors", "in the park, near the lake,");
        p.sees_text(&block("goal", ".text"), "near the lake");
        p.sees_text(&block("goal", ".message"), "Twelve who read the last book.");
        assert!(
            (p.top(&input("ask:bring")) - top).abs() < STILL,
            "{:?} {size:?}",
            b.engine
        );
        p.type_text("tence, and Łukasz 🧺");
        assert_eq!(p.value(&input("ask:bring")), "Half a sentence, and Łukasz 🧺");
        p.written("ask:bring");
        p.press(&block("food", &key("write-own")));
        p.fill(&input("own:food"), "Sou");
        p.written("own:food");

        // The same after a reload: the place, the words, and nothing sent.
        p.scroll(p.measure()["scroll"].as_f64().unwrap() + p.top("[data-block=invitation]") + 30.0);
        let top = p.top("[data-block=invitation]");
        p.keeps("the place is kept", |k| k["places"][0]["block"] == "invitation");
        p.reload();
        p.sees(&input("ask:bring"));
        p.online();
        assert_eq!(p.value(&input("ask:bring")), "Half a sentence, and Łukasz 🧺");
        assert_eq!(p.value(&input("own:food")), "Sou");
        assert!(
            (p.top("[data-block=invitation]") - top).abs() < STILL,
            "{:?} {size:?}",
            b.engine
        );
        assert_eq!(names(&doc).iter().filter(|n| *n == "question").count(), 2);
        assert_eq!(p.errors(), [""; 0]);
    });
}

pub fn a_selection_is_seen_and_lives_on() {
    let w = world();
    everywhere(|b, size| {
        let name = format!("{}-{}.md", b.engine.name(), size.name());
        let doc = w.shared(&name, &example::text());
        let p = w.reader(b, "reader", size, &name);
        // In a cell of a table; the agent writes elsewhere meanwhile.
        p.select(&block("afternoon", ".text"), "the talk", "the book");
        p.sees_text(&key("chosen"), "the talk about the book");
        retext(&doc, "bring", "no glass", "no glass at all");
        p.sees_text(&block("bring", ".text"), "no glass at all");
        assert_eq!(p.tell("selected", json!({})), "the talk about the book");
        // And in this very block, before the words.
        retext(
            &doc,
            "afternoon",
            "free from noon",
            "free from noon on, and we may take the piano too",
        );
        p.sees_text(&block("afternoon", ".text"), "the piano");
        p.press_key("ask");
        p.sees_text(&field("ask:afternoon", &key("quote")), "the talk about the book");
        p.send("ask:afternoon", "Who begins?");
        until("the question is there", || document(&doc).threads.len() == 4);
        let now = document(&doc);
        let t = now.threads.iter().find(|t| t.id.to_string() == "t0004").unwrap();
        assert_eq!(t.anchor.quote, "the talk about the book");
        p.sees_text(&block("afternoon", ".thread .quote"), "the talk about the book");
        p.delivered();
    });
}

/// How many quotes a thread shows, and the words of the first.
fn quotes(p: &Person, thread: &str) -> (u64, String) {
    let at = format!("[data-thread={thread}] .quote");
    let first = p.text(&at);
    (p.count(&at), first.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Words of several places are one comment on the first of them; words of a message are a reply.
pub fn any_words_can_be_commented() {
    let w = world();
    everywhere(|b, size| {
        let name = format!("{}-{}.md", b.engine.name(), size.name());
        let doc = w.shared(&name, &example::text());
        let p = w.reader(b, "reader", size, &name);
        p.select(".reading", "nobody has to pay", "Each person brings");
        p.press_key("ask");
        p.sees_text(&field("ask:food", &key("quote")), "Each person");
        p.send("ask:food", "Who counts?");
        until("the question is there", || document(&doc).threads.len() == 4);
        let now = document(&doc);
        let t = now.threads.iter().find(|t| t.id.to_string() == "t0004").unwrap();
        let all = t.messages[0].selected.clone().expect("all the words");
        assert_eq!(all.blocks, ["food", "bring"]);
        assert_eq!(
            all.text,
            "nobody has to pay for the others.\n\nWhat to bring\nEach person brings"
        );
        assert_eq!(
            (t.block(), t.anchor.quote.as_str()),
            ("food", "nobody has to pay for the others.")
        );
        p.delivered();
        // One quote with all the words: that of the place would say the first of them again.
        let whole = "«nobody has to pay for the others. What to bring Each person brings»";
        assert_eq!(quotes(&p, "t0004"), (1, whole.into()));

        // The agent answers in the same discussion: the words picked there stay picked.
        let said = "[data-thread=t0003]";
        p.select(said, "one for", "people");
        p.sees(&key("reply-words"));
        agent(&doc, answer(3, "There is a larger one too."));
        p.sees_text(said, "a larger one");
        assert_eq!(p.tell("selected", json!({})), "one for eight people");
        p.press_key("reply-words");
        p.sees_text(&field("reply:t0003", &key("quote")), "one for eight people");
        p.send("reply:t0003", "Is it dry?");
        let last = || document(&doc).threads[2].messages.last().unwrap().clone();
        until("the reply is there", || last().text == "Is it dry?");
        let words = last().selected.expect("the words");
        assert_eq!(words.text, "one for eight people");
        assert_eq!(words.of.unwrap().to_string(), "t0003.2");
        p.delivered();
        // The words of a reply leave the quote of the place where it was.
        assert_eq!(quotes(&p, "t0003"), (2, "«no roof» in an option".into()));
        assert_eq!(p.errors(), [""; 0]);
    });
}

/// The page speaks to the person; the document gets their words and no others.
pub fn the_language_stays_on_the_page() {
    let w = world();
    let doc = w.shared("picnic.md", &example::text());
    everywhere(|b, size| {
        let p = b.person_with("reader", size, &w.url, json!({ "locale": "ru-RU" }));
        w.enter(&p, "picnic.md");
        p.sees_text(&key("next"), "Следующее решение");
        p.press(&block("bring", &key("ask-block")));
        let words = format!("Who has a tent, {} {}?", b.engine.name(), size.name());
        p.send("ask:bring", &words);
        until("it came", || read(&doc).contains(&words));
        p.delivered();
        assert!(fits(&p, "in another language")["overflow"] == 0);
    });
    assert_eq!(names(&doc).len(), 4);
    let kept = format!("{}{:?}", read(&doc), crate::world::events(&doc));
    assert!(!kept.chars().any(|c| ('а'..='я').contains(&c)), "{kept}");
}
