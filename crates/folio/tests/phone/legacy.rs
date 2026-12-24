//! Files that are older or not folio's own: the page changes what the person did and no other line.

use folio::host::{self, Paths};
use folio_core::{Kind, MessageKind, Op, ThreadId};
use serde_json::json;

use crate::browser::{block, key};
use crate::relay_common::NOW;
use crate::world::{document, engines, names, range, read, until, world};

/// A file of an older folio with things nobody knows now, and an own way of writing.
const OLD: &str = "\u{feff}---\r
folio: 1\r
title:   'An old plan'   # mine\r
mood: hopeful\r
extra:\r
  - one\r
  -  two\r
---\r
\r
Words before the first block.\r
\r
Goal {#goal colour=blue .mine}\r
----\r
\r
*   Keep   the  paths\r
*   and the __old__ way\r
\r
q> {#t0001.1 «the  paths» ctx=\"*   Keep   |the  paths|\\n*   and the __old__ way\" note=here at=11}\r
q> All of them?\r
a> {#t0001.2 re=t0001.1}\r
a> Every one.\r
\r
## Store {#store .decision shape=round}\r
\r
Where?\r
\r
- [ ] a) Here {rec size=2}\r
- [ ] b) There\r
- own:\r
\r
Because.\r
\r
<!-- a note of the author -->";

/// What the page and the window do with the same file, one after the other.
pub fn an_old_file() {
    let w = world();
    engines(|b, size| {
        let name = format!("{}.md", b.engine.name());
        let doc = w.shared(&name, OLD);
        let twin = w.computer.at.path().join(format!("twin-{name}"));
        std::fs::write(&twin, OLD).unwrap();
        let twin = w.computer.at.home().doc(&twin).unwrap();
        let p = w.reader(b, "reader", size, &name);
        p.sees_text(&block("goal", ".message"), "Every one.");
        assert_eq!(read(&doc), OLD, "to read it changes nothing");

        p.choose("store", 1);
        until("it is chosen", || names(&doc).len() == 1);
        p.ask_about(
            &block("goal", ".text"),
            ("and the", "way"),
            "ask",
            "ask:goal",
            "Which way?",
        );
        until("it is asked", || names(&doc).len() == 2);
        p.press(&format!("[data-thread=t0001] {}", key("reply")));
        p.send("reply:t0001", "Good.");
        until("it is replied", || names(&doc).len() == 3);
        p.delivered();

        let act = |kind| host::apply(&twin, Op::person(kind), NOW).unwrap();
        act(Kind::Pick {
            block: "store".into(),
            option: 1,
            base: None,
        });
        let seen = document(&twin).block("goal").unwrap().text();
        act(Kind::Ask {
            thread: None,
            block: "goal".into(),
            range: Some(range(&seen, "and the __old__ way")),
            text: "Which way?".into(),
            kind: MessageKind::Question,
        });
        act(Kind::Reply {
            thread: ThreadId::from_number(1).unwrap(),
            text: "Good.".into(),
            kind: MessageKind::Question,
        });
        assert_eq!(read(&doc), read(&twin), "the same bytes as from the window");
        // Every line of before is there, but the option that was chosen and the head of its
        // decision, which says now who chose.
        let now = read(&doc);
        let lines: Vec<&str> = now.split_inclusive('\n').collect();
        let mut at = 0;
        let touched = ["- [ ] b)", "## Store"];
        for line in OLD
            .split_inclusive('\n')
            .filter(|l| !touched.iter().any(|t| l.starts_with(t)))
        {
            let found = lines[at..].iter().position(|l| *l == line);
            at += 1 + found.unwrap_or_else(|| panic!("changed or moved: {line:?}\n{now}"));
        }
        assert!(now.contains("- [x] b) There"));
        let head = now.lines().find(|l| l.starts_with("## Store")).unwrap();
        assert!(
            head.starts_with("## Store {#store .decision shape=round by=person@"),
            "{head}"
        );
        assert_eq!(p.errors(), [""; 0]);
    });
}

const PLAIN: &str = "# Shopping   \n\nBuy *two*  loaves and some __salt__.\n\n* a\n+ b\n\n```sh\necho hi\n```\n\n# Way\n\n- [ ] By bus\n- [ ] On foot\n";

/// Ordinary Markdown is never written: what is said about it stands beside it.
pub fn ordinary_markdown() {
    let w = world();
    engines(|b, size| {
        let name = format!("{}.md", b.engine.name());
        let doc = w.shared(&name, PLAIN);
        let p = w.reader(b, "reader", size, &name);
        p.ask_about(
            "[data-block] .text >> nth=0",
            ("two", "salt"),
            "ask",
            "ask:shopping",
            "Rye or wheat?",
        );
        until("it is asked", || names(&doc).len() == 1);
        p.press(&block("way", &key("ask-block")));
        p.press("[data-field=\"ask:way\"] [data-key=kind-instruction]");
        p.send("ask:way", "Take the bus.");
        until("both came", || names(&doc) == ["question", "instruction"]);
        p.sees_text(&block("shopping", ".thread .quote"), "salt");
        p.delivered();
        assert_eq!(read(&doc), PLAIN, "not a byte of it is folio's");
        let beside = std::fs::read_to_string(Paths::of(&doc).annotations()).unwrap();
        assert!(beside.contains("Rye or wheat?") && beside.contains("Take the bus."));
        let now = document(&doc);
        assert_eq!(now.threads[0].anchor.quote, "two*  loaves and some __salt");
        // It is finished like any other, with the instruction for the agent.
        p.press_key("done");
        p.sees_state("[data-key=holds][data-state=done]");
        assert_eq!(read(&doc), PLAIN);
        let out = crate::common::folio(&w.computer.at.path(), &["result", &name, "--json"], None);
        assert!(out.out.contains("Take the bus."), "{}", out.out);
        assert_eq!(p.errors(), [""; 0]);
        assert_eq!(p.kept()["actions"], json!([]));
    });
}
