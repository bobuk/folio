//! The whole way in the test's own folder: the person selects words of each part in the window
//! over a file, the file is closed and opened again, the agent answers with the real binary.

use folio::window::FileHost;
use folio_core::{Document, Resolution};
use folio_ui::{Lang, Options, Window};
use rune::{App, Env, Key, KeyEvent, Mods, Runtime};

use super::*;

const PARTS: &str = "---
folio: 1
---

## Store {#store .decision}

Where do **notes** live?

- small notes
- old notes

- [ ] a) SQLite keeps **notes** in one file {rec}
- [ ] b) Files hold `notes` and more

  | notes | place |
  | --- | --- |
  | new notes | disk |
- [x] own: Both, notes and an index

Copying notes is easy.
";

/// Part, the option's label, the drawn text the word is picked in, and where «notes» is then in
/// the source of the part.
const ASKED: [(&str, Option<&str>, &str, usize); 6] = [
    ("question", None, "old notes", 2),
    ("option_label", Some("b"), "b", 0),
    ("option_text", Some("a"), "SQLite keeps", 0),
    ("option_text", Some("b"), "new notes", 2),
    ("own", None, "Both, notes", 0),
    ("reason", None, "Copying notes", 0),
];

struct Win {
    rt: Runtime<Window>,
    t: f64,
}

fn clock() -> i64 {
    1_000_000
}

fn window(d: &TempDir) -> Win {
    let host = FileHost::new(&d.path().join("plan.md"));
    let options = Options {
        lang: Lang::En,
        ..Options::default()
    };
    let rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(host, options, clock))
        .headless_runtime((900.0, 3000.0), Env::new(true, 1.0));
    let mut w = Win { rt, t: 0.0 };
    w.rt.frame(0.0);
    w.settle();
    w
}

/// The key of a part's words in the window; options stand there by their place.
fn key(part: &str, option: Option<&str>) -> String {
    let place = option.map_or("x".into(), |o| usize::from(o == "b").to_string());
    format!("part-{part}-{place}-store")
}

impl Win {
    fn settle(&mut self) {
        self.t += 2.0;
        self.rt.frame(self.t);
    }

    /// The point of byte `at` of the drawn text at `path`.
    fn spot(&self, path: &str, [x, y, w, h]: [f32; 4], at: usize) -> (f32, f32) {
        let y = y + h / 2.0;
        let mut hits = (0..w as usize * 2).map(|i| x + i as f32 / 2.0);
        let hit = |&px: &f32| self.rt.text_offset_at(path, px, y) == Some(at);
        (hits.find(hit).unwrap_or_else(|| panic!("{path} {at}")), y)
    }

    /// Drags over `words` in the drawn text of `part` that starts with `text`.
    fn select(&mut self, part: &str, text: &str, words: &str) {
        // The card of the question before may still be coming in above these words.
        self.settle();
        let els = self.rt.elements();
        let drawn = |e: &&rune::ElementInfo| {
            e.path.split('/').any(|p| p == part) && e.text.as_deref().is_some_and(|t| t.starts_with(text))
        };
        let e = els
            .iter()
            .find(drawn)
            .unwrap_or_else(|| panic!("no «{text}» in {part}"));
        let at = e.text.as_deref().unwrap().find(words).unwrap();
        let from = self.spot(&e.path, e.rect, at);
        let to = self.spot(&e.path, e.rect, at + words.len());
        self.rt.pointer_move(from.0, from.1);
        self.rt.pointer_down(from.0, from.1);
        self.rt.pointer_move(f32::midpoint(from.0, to.0), to.1);
        self.rt.frame(0.02);
        self.rt.pointer_move(to.0, to.1);
        self.rt.frame(0.02);
        self.rt.pointer_up(to.0, to.1);
        self.settle();
        self.settle();
    }

    fn key(&mut self, key: Key, cmd: bool) {
        let mods = Mods { cmd, ..Mods::default() };
        self.rt.key(KeyEvent { key, mods });
        self.settle();
    }

    fn picture(&mut self, part: &str) -> Vec<u8> {
        self.rt.capture_subtree_pixels(part).unwrap().rgba().to_vec()
    }

    fn says(&self, key: &str) -> String {
        let els = self.rt.elements();
        let inside = els.iter().filter(|e| e.path.split('/').any(|p| p == key));
        inside.filter_map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
    }
}

fn read(d: &TempDir) -> Document {
    folio::host::read(&d.path().join("plan.md")).unwrap().doc
}

/// The part, the option's label, the quote and its place, as the file has them.
fn found(doc: &Document, n: usize) -> (String, Option<String>, String, usize) {
    let t = &doc.threads[n];
    let b = doc.block("store").unwrap();
    let part = t.anchor.part.as_ref().expect("no part");
    let options = &b.content.decision().unwrap().options;
    let option = part.option.as_ref().map(|id| {
        options
            .iter()
            .find(|o| o.id.as_ref() == Some(id))
            .unwrap()
            .label
            .clone()
    });
    let Resolution::Resolved { start, end } = b.resolve(&t.anchor) else {
        panic!("{:?}", t.anchor)
    };
    let text = b.anchored_text(&t.anchor).unwrap();
    let quote: String = text.chars().skip(start).take(end - start).collect();
    let before: String = text.chars().take(start).collect();
    let nth = before.matches(&quote).count();
    (part.kind.to_string(), option, quote, nth)
}

#[test]
fn a_question_on_each_part_survives_the_file_and_is_answered_in_its_thread() {
    let d = plan(PARTS);
    let mut w = window(&d);
    let clean: Vec<_> = ASKED.iter().map(|a| w.picture(&key(a.0, a.1))).collect();
    let mut wanted = Vec::new();
    for (n, (part, option, text, nth)) in ASKED.into_iter().enumerate() {
        let words = if part == "option_label" { "b" } else { "notes" };
        w.select(&key(part, option), text, words);
        w.key(Key::Tab, false);
        w.key(Key::Text(format!("question {n}")), false);
        w.key(Key::Enter, true);
        wanted.push((part.to_string(), option.map(String::from), words.to_string(), nth));
        let doc = read(&d);
        assert_eq!(doc.threads.len(), n + 1, "{part} {option:?}: {:?}", w.rt.state.error);
        assert_eq!(found(&doc, n), wanted[n]);
    }
    drop(w);
    let saved = source(&d);
    assert!(
        saved.starts_with(
            &PARTS
                .replace("{rec}", "{rec #o0002}")
                .replace("Files hold `notes` and more", "Files hold `notes` and more {#o0001}")
                [..PARTS.find("Copying").unwrap()]
        ),
        "{saved}"
    );

    // Opened again: the same places, painted, each thread with its part.
    let mut w = window(&d);
    assert_eq!(source(&d), saved, "opening wrote the file");
    let doc = read(&d);
    for (n, (part, option, ..)) in ASKED.into_iter().enumerate() {
        assert_eq!(found(&doc, n), wanted[n]);
        assert_ne!(
            w.picture(&key(part, option)),
            clean[n],
            "{part} {option:?} is not painted"
        );
        let named = w.says(&format!("part-of-t000{}", n + 1));
        assert!(
            option.is_none_or(|o| named.contains(o)) && named.starts_with("in "),
            "{named}"
        );
    }
    drop(w);

    // The agent reads them and answers one by its message.
    let pending = json(&run(&d, &["pending", "plan.md", "--json"]).out);
    let pending = pending.as_array().unwrap();
    assert_eq!(pending.len(), ASKED.len());
    for (p, (part, _, quote, _)) in pending.iter().zip(&wanted) {
        assert_eq!(
            (p["part"].as_str(), p["quote"].as_str()),
            (Some(&**part), Some(&**quote))
        );
        assert_eq!(p["option"].is_string(), part.starts_with("option"));
        assert!(p["part_text"].as_str().unwrap().contains(quote));
    }
    assert!(
        pending[3]["part_text"]
            .as_str()
            .unwrap()
            .contains("| new notes | disk |")
    );
    run(
        &d,
        &["answer", "plan.md", "--to", "t0004.1", "On **disk**, in a folder."],
    );
    let w = window(&d);
    assert!(
        w.says("thread-t0004").contains("On disk, in a folder."),
        "{}",
        w.says("thread-t0004")
    );
    let doc = read(&d);
    assert_eq!((doc.threads.len(), doc.threads[3].messages.len()), (6, 2));
    assert_eq!(found(&doc, 3), wanted[3]);
    assert_eq!(run(&d, &["check", "plan.md"]).out, "");
}

#[test]
fn an_unsent_question_on_a_part_is_kept_beside_the_file_and_opens_on_the_same_option() {
    // Both options say the same, and neither has an id.
    let src = "---\nfolio: 1\n---\n\n## Store {#store .decision}\n\nWhere?\n\n\
        - [ ] a) Old notes here\n- [ ] b) Old notes here\n- own:\n";
    let d = plan(src);
    let mut w = window(&d);
    w.select(&key("option_text", Some("b")), "Old notes", "notes");
    w.key(Key::Tab, false);
    w.key(Key::Text("Which ones?".into()), false);
    drop(w);
    assert_eq!(source(&d), src, "typing wrote the document");
    let notes = std::fs::read_to_string(d.path().join(".folio/plan.md.unfinished.json")).unwrap();
    let at = &json(&notes)["items"][0]["place"]["ask_part"];
    assert_eq!(
        (&at["block"], &at["words"]["option"]["label"]),
        (&"store".into(), &"b".into())
    );
    assert!(!run(&d, &["pending", "plan.md", "--json"]).out.contains("Which ones?"));

    let mut w = window(&d);
    let (x, y) = w.rt.find("kept-open-store-0").expect("no row of the kept question");
    w.rt.pointer_down(x, y);
    w.rt.pointer_up(x, y);
    w.settle();
    w.settle();
    w.key(Key::Enter, true);
    let doc = read(&d);
    assert_eq!(doc.threads[0].messages[0].text, "Which ones?");
    assert_eq!(
        found(&doc, 0),
        ("option_text".into(), Some("b".into()), "notes".into(), 0)
    );
    let notes = std::fs::read_to_string(d.path().join(".folio/plan.md.unfinished.json")).unwrap();
    assert_eq!(json(&notes)["items"], serde_json::json!([]));
}
