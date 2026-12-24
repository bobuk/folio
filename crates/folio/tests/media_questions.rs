//! Questions about code, diagrams and images the whole way: asked in the window over a file, read
//! and answered by the agent with the real binary, seen in the window opened again.
#![cfg(feature = "window")]

mod common;

use std::path::PathBuf;

use common::folio;
use common::window::Win;
use rstest::rstest;
use rune::Key;
use serde_json::Value;
use tempfile::TempDir;

const SIZE: (f32, f32) = (900.0, 4200.0);

const FLOW: &str = "```mermaid\nflowchart TD\n  A[Читаю] --> B[Пишу]\n```";
const TWINS: &str = "```rust\nlet чай = \"чай\";\nlet чай = \"чай\"; // 🫖\n```";
const PICTURE: &str = "![План](<img/a b.png> \"Name\")";

/// A text block and a decision, both with code, a diagram and an image.
fn document() -> String {
    format!(
        "---\nfolio: 1\n---\n\n## Look {{#look}}\n\nThe code:\n\n{TWINS}\n\n{FLOW}\n\n{PICTURE} and {PICTURE}.\n\n\
         ## Store {{#store .decision}}\n\nWhich?\n\n{TWINS}\n\n\
         - [ ] a) First\n\n  {}\n- [ ] b) Second {PICTURE}\n- [x] own: Mine {PICTURE}\n\n{TWINS}\n",
        FLOW.replace('\n', "\n  "),
    )
}

struct Project(TempDir);

impl Project {
    fn new(src: &str) -> Project {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("img")).unwrap();
        let red = [200, 30, 30, 255].repeat(60 * 30);
        let png = rune::encode_png_rgba8(60, 30, &red).unwrap();
        std::fs::write(d.path().join("img/a b.png"), png).unwrap();
        std::fs::write(d.path().join("plan.md"), src).unwrap();
        Project(d)
    }

    fn file(&self) -> PathBuf {
        self.0.path().join("plan.md")
    }

    fn source(&self) -> String {
        std::fs::read_to_string(self.file()).unwrap()
    }

    fn window(&self) -> Win {
        Win::of_file(&self.file(), SIZE)
    }

    fn run(&self, args: &[&str]) -> String {
        let r = folio(self.0.path(), args, None);
        assert_eq!(r.code, 0, "{args:?}: {}", r.err);
        r.out
    }

    fn pending(&self) -> Vec<Value> {
        serde_json::from_str(&self.run(&["pending", "plan.md", "--json"])).unwrap()
    }

    /// The quote of question `n` and how many same ones are before it in its text.
    fn found(&self, n: usize) -> (String, usize) {
        let doc = folio::host::read(&self.file()).unwrap().doc;
        let t = &doc.threads[n];
        let b = doc.block(t.block()).unwrap();
        let folio_core::Resolution::Resolved { start, end } = b.resolve(&t.anchor) else {
            panic!("{:?}", t.anchor);
        };
        let text = b.anchored_text(&t.anchor).unwrap();
        let quote: String = text.chars().skip(start).take(end - start).collect();
        let before: String = text.chars().take(start).collect();
        (quote.clone(), before.matches(&quote).count())
    }
}

fn send(w: &mut Win, words: &str) {
    w.type_text(words);
    w.key(Key::Enter, true);
}

/// How the person asks: the Ask of a diagram or an image, or words picked in the code.
#[derive(Clone, Copy)]
enum How {
    Button(&'static str),
    Pick(&'static str, &'static str, &'static str),
}

#[rstest]
#[case("look", None, How::Pick("md-look", "\"; // 🫖", "; //"), "\"; //", 0)]
#[case(
    "look",
    None,
    How::Pick("md-look", "let", "let чай"),
    "let чай = \"чай\";\nlet чай",
    0
)]
#[case("look", None, How::Button("media-md-look-c1-ask"), FLOW, 0)]
#[case("look", None, How::Button("media-md-look-p1-ask"), PICTURE, 1)]
#[case("store", Some(("question", None)), How::Pick("part-question-x-store", "// 🫖", "🫖"), "// 🫖", 0)]
#[case("store", Some(("option_text", Some("a"))), How::Button("media-part-option_text-0-store-c0-ask"), FLOW, 0)]
#[case("store", Some(("option_text", Some("b"))), How::Button("media-part-option_text-1-store-p0-ask"), PICTURE, 0)]
#[case("store", Some(("own", None)), How::Button("media-part-own-x-store-p0-ask"), PICTURE, 0)]
#[case("store", Some(("reason", None)), How::Pick("part-reason-x-store", "// 🫖", "🫖"), "// 🫖", 0)]
fn a_question_goes_through_the_file_to_the_agent_and_back(
    #[case] block: &str,
    #[case] part: Option<(&str, Option<&str>)>,
    #[case] how: How,
    #[case] quote: &str,
    #[case] nth: usize,
) {
    let p = Project::new(&document());
    let mut w = p.window();
    match how {
        How::Button(key) => w.press(key),
        How::Pick(key, from, to) => {
            w.select(key, from, to);
            w.key(Key::Tab, false);
        }
    }
    send(&mut w, "Почему так?");
    assert!(w.says("thread-t0001").contains("Почему так?"), "{:?}", w.rt.state.error);
    drop(w);
    assert_eq!(p.found(0), (quote.to_owned(), nth));

    // The queue of the agent.
    let pending = p.pending();
    assert_eq!(pending.len(), 1);
    let q = &pending[0];
    assert_eq!(
        (q["block"].as_str(), q["quote"].as_str()),
        (Some(block), Some(quote)),
        "{q}"
    );
    assert_eq!(q["anchor"]["state"], "resolved");
    assert_eq!(q["part"].as_str(), part.map(|(p, _)| p));
    let option = part.and_then(|(_, o)| o);
    assert_eq!(q["option"].is_string(), option.is_some());
    p.run(&["answer", "plan.md", "--to", "t0001.1", "Так **проще**."]);

    // Opened again: the thread with the answer, the words found again, and nothing was chosen.
    let mut w = p.window();
    let thread = w.says("thread-t0001");
    assert!(
        thread.contains("Почему так?") && thread.contains("Так проще."),
        "{thread}"
    );
    w.rest();
    drop(w);
    assert_eq!(p.found(0), (quote.to_owned(), nth));
    assert_eq!(p.pending().len(), 0);
    let doc = folio::host::read(&p.file()).unwrap().doc;
    let dec = doc.block("store").unwrap().content.decision().unwrap();
    assert_eq!((dec.chosen, dec.own.is_some(), dec.options.len()), (None, true, 2));
    if let Some(label) = option {
        let id = doc.threads[0].anchor.part.as_ref().unwrap().option.as_ref();
        let named = dec.options.iter().find(|o| o.id.as_ref() == id).unwrap();
        assert_eq!(named.label, label);
    }
    assert_eq!(p.run(&["check", "plan.md"]), "");
}

/// The file changed by hand after the question on the second of two same diagrams.
#[rstest]
#[case::shifted("More words here.\n\n{F}\n\nTwo.\n\n{F}", "resolved")]
#[case::doubled("{F} {F}\n\n{F}\n\n{F}\n\nOther.", "ambiguous")]
#[case::gone("No diagram.", "orphaned")]
fn a_quote_of_a_diagram_follows_the_rules_of_every_quote(#[case] now: &str, #[case] state: &str) {
    let before = format!("---\nfolio: 1\n---\n\n## Look {{#look}}\n\nOne.\n\n{FLOW}\n\nTwo.\n\n{FLOW}\n");
    let p = Project::new(&before);
    let mut w = p.window();
    w.press("media-md-look-c1-ask");
    send(&mut w, "Why?");
    drop(w);
    let body = before.split_once("{#look}\n\n").unwrap().1.trim_end().to_owned();
    let saved = p.source();
    std::fs::write(p.file(), saved.replacen(&body, &now.replace("{F}", FLOW), 1)).unwrap();
    // The same words by the same rules, whatever they are.
    let words = p.pending()[0]["anchor"]["state"].as_str().unwrap().to_owned();
    assert_eq!(words, state);
    let w = p.window();
    assert!(w.says("thread-t0001").contains("Why?"));
}

/// A document of before folio drew code, with a discussion of its own in it. The place of its quote is
/// written down as a save writes it, so a save has nothing to add there.
const OLD: &str = "---\nfolio: 1\ntitle: Old\n---\n\nBefore all.\r\n\n## Look {#look}\n\n\
    ~~~js\nlet  a = 1;\t\n~~~\n\n![x](gone.png)   \n\n\
    q> {#t0001.1 «let  a» ctx=\"~~~js\\n|let  a| = 1;\\t\\n~~~\\n\\n![x](gone.pn\" kind=question at=6}\nq> Why?\na> {#t0001.2 re=t0001.1}\na> So.\n\n\n## Last {#last}\n\n```mermaid\nnot one\n```\n\n\n";

#[test]
fn looking_at_a_document_writes_nothing() {
    for src in [document(), OLD.to_owned()] {
        let p = Project::new(&src);
        let mut w = p.window();
        for dy in [-600.0, -600.0, 900.0] {
            w.rt.wheel(450.0, 400.0, dy);
            w.rest();
        }
        if w.has("media-md-look-c1-open") {
            w.press("media-md-look-c1-open");
            assert!(w.has("media-zoom"));
            w.key(Key::Escape, false);
            w.press("media-md-look-c1-copy");
        }
        drop(w);
        assert_eq!(p.source(), src);
        let left: Vec<_> = std::fs::read_dir(p.0.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| n != "img" && n != "plan.md" && n != ".folio")
            .collect();
        assert_eq!(left.len(), 0, "{left:?}");
    }
}

/// Every byte that is not of the new thread stays, in a file with odd spaces and line ends too.
#[test]
fn a_question_changes_only_its_own_place_in_the_file() {
    let p = Project::new(OLD);
    let mut w = p.window();
    w.press("media-md-last-c0-ask");
    // A diagram that is not drawn is asked about too.
    send(&mut w, "What is it?");
    drop(w);
    let now = p.source();
    let same = OLD.bytes().zip(now.bytes()).take_while(|(a, b)| a == b).count();
    assert!(same >= OLD.trim_end().len(), "{}", &now[same..]);
    let added = &now[same..];
    assert!(added.contains("What is it?"), "{now}");
    for word in ["svg", "png", "width", "media"] {
        assert!(!added.contains(word), "it keeps how the page was drawn: {added}");
    }
}
