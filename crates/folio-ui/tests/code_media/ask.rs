//! Questions: about words in code, about a whole diagram and a whole image.

use folio_core::{Kind, MessageKind, Op, PartKind, Resolution};
use folio_ui::Host;
use rune::{Key, Mods};

use super::*;

/// The Ask of the last op: its block and its characters.
fn asked(m: &MediaWin) -> (String, Option<(usize, usize)>) {
    match m.w.last_op().unwrap().kind {
        Kind::Ask { block, range, .. } => (block, range.map(|r| (r.start, r.end))),
        other => panic!("not an Ask: {other:?}"),
    }
}

/// The characters of `src` from byte `at` for the length of `words`.
fn chars(src: &str, at: usize, words: &str) -> Option<(usize, usize)> {
    let start = src[..at].chars().count();
    Some((start, start + words.chars().count()))
}

fn send(m: &mut MediaWin, words: &str) {
    m.w.type_text(words);
    m.w.press("ask-send");
}

/// Two lines with the same Cyrillic word, twice in each.
const TWINS: &str = "Код:\n\n```rust\nlet чай = \"чай\";\nlet чай = \"чай\"; // 🫖\n```\n\nИ чай.";

#[test]
fn a_part_of_a_line_is_quoted_from_the_place_it_was_picked_at() {
    for (n, (at, _)) in TWINS.match_indices("чай").take(4).enumerate() {
        let mut m = text(TWINS);
        m.all();
        let (path, rect, drawn) = m.w.drawn("md-goal", "let чай", 0);
        let i = drawn.match_indices("чай").nth(n).unwrap().0;
        let from = m.w.spot(&path, rect, i);
        let to = m.w.spot(&path, rect, i + "чай".len());
        m.w.drag(from, to);
        m.w.comment();
        assert_eq!(m.w.quote().as_deref(), Some("чай"));
        m.w.write("Почему?");
        m.w.press("ask-send");
        assert_eq!(asked(&m), ("goal".into(), chars(TWINS, at, "чай")), "the word {n}");
    }
}

#[test]
fn several_lines_are_quoted_with_their_breaks() {
    let src = "```python\ndef a():\n    return 1\n\ndef b():\n    return 1\n```";
    let mut m = text(src);
    m.all();
    let (path, rect, drawn) = m.w.drawn("md-goal", "def b", 0);
    let at = |w: &str| drawn.rfind(w).unwrap();
    let (from, to) = (at("def b"), at("return 1") + "return".len());
    let (from, to) = (m.w.spot(&path, rect, from), m.w.spot(&path, rect, to));
    m.w.drag(from, to);
    m.w.comment();
    assert_eq!(m.w.quote().as_deref(), Some("def b():\n    return"));
    m.w.write("Why?");
    m.w.press("ask-send");
    let want = "def b():\n    return";
    assert_eq!(asked(&m).1, chars(src, src.find(want).unwrap(), want));
}

#[test]
fn a_selection_in_the_code_of_an_option_names_its_part_and_chooses_nothing() {
    let code = "```rust\nlet a = 1;\nlet a = 1;\n```";
    let mut m = decision("Which?", [code, code], "");
    m.all();
    let part = "part-option_text-1-store";
    let (path, rect, drawn) = m.w.drawn(part, "let a", 0);
    let i = drawn.rfind("a = 1").unwrap();
    let (from, to) = (m.w.spot(&path, rect, i), m.w.spot(&path, rect, i + 5));
    m.w.drag(from, to);
    m.w.write("Why?");
    m.w.press("ask-send");
    let Kind::AskPart { block, words, .. } = m.w.last_op().unwrap().kind else {
        panic!("not on a part");
    };
    assert_eq!((block.as_str(), words.part), ("store", PartKind::OptionText));
    let start = code.rfind("a = 1").unwrap();
    assert_eq!((words.range.start, words.range.end), (start, start + 5));
    assert_eq!(words.option.unwrap().label, "Way 1");
    assert_eq!(m.w.host.applied().len(), 1, "only the question");
}

#[test]
fn a_question_about_a_diagram_or_an_image_quotes_its_whole_source() {
    let src = format!("Схема:\n\n{FLOW}\n\nТа же:\n\n{FLOW}\n\nИ {PICTURE} и {PICTURE} тут.");
    for (key, whole, n) in [("c0", FLOW, 0), ("c1", FLOW, 1), ("p0", PICTURE, 0), ("p1", PICTURE, 1)] {
        let mut m = text(&src);
        m.all();
        m.press(&format!("media-md-goal-{key}-ask"));
        assert_eq!(m.w.quote().as_deref(), Some(whole));
        send(&mut m, "Почему?");
        let at = src.match_indices(whole).nth(n).unwrap().0;
        assert_eq!(asked(&m), ("goal".into(), chars(&src, at, whole)), "{key}");
        // The thread is there with its quote.
        assert!(m.w.says("thread-t0001").contains("Почему?"));
    }
}

#[test]
fn a_question_about_a_picture_in_an_option_names_its_part_and_chooses_nothing() {
    let mut m = decision(PICTURE, [FLOW, FLOW], FLOW);
    m.all();
    let parts = [
        ("question-x-store-p0", PartKind::Question, None, PICTURE),
        ("option_text-1-store-c0", PartKind::OptionText, Some("Way 1"), FLOW),
        ("reason-x-store-c0", PartKind::Reason, None, FLOW),
    ];
    for (key, kind, option, whole) in parts {
        m.press(&format!("media-part-{key}-ask"));
        assert_eq!(m.w.quote().as_deref(), Some(whole));
        send(&mut m, "Why?");
        let Kind::AskPart { words, .. } = m.w.last_op().unwrap().kind else {
            panic!("not on a part");
        };
        assert_eq!((words.part, words.range.start), (kind, 0));
        assert_eq!(words.range.end, whole.chars().count());
        assert_eq!(words.option.map(|o| o.label).as_deref(), option);
    }
    assert!(
        m.w.host
            .applied()
            .iter()
            .all(|o| matches!(o.kind, Kind::AskPart { .. }))
    );
}

#[test]
fn typed_words_stay_when_a_question_about_a_picture_is_asked() {
    let mut m = text(&format!("Some words.\n\n{FLOW}"));
    m.all();
    m.w.press("ask-goal");
    m.w.type_text("Not sent yet");
    m.press("media-md-goal-c0-ask");
    assert_eq!(m.w.rt.state.composer.as_ref().unwrap().edit.text, "Not sent yet");
}

/// The quote after the agent rewrote the block.
fn after(old: &str, new: &str) -> Resolution {
    let mut m = text(old);
    m.all();
    m.press("media-md-goal-c0-ask");
    send(&mut m, "Why?");
    let d = m.w.host.document();
    let b = d.block("goal").unwrap();
    let revise = Kind::Revise {
        block: "goal".into(),
        base: b.content_version(),
        content: Content::Text { text: new.into() },
        depends_on: None,
        heading: None,
    };
    m.w.host.apply(Op::agent(revise)).unwrap();
    m.all();
    let d = m.w.host.document();
    assert!(m.w.says("thread-t0001").contains("Why?"), "the thread is there");
    d.block("goal").unwrap().resolve(&d.threads[0].anchor)
}

#[test]
fn a_quote_of_a_diagram_moves_with_it_and_is_lost_as_any_other() {
    let shifted = format!("New words before.\n\n{FLOW}");
    let start = "New words before.\n\n".chars().count();
    let end = start + FLOW.chars().count();
    assert_eq!(after(FLOW, &shifted), Resolution::Resolved { start, end });
    assert_eq!(after(FLOW, "No diagram any more."), Resolution::Orphaned);
    let old = format!("One.\n\n{FLOW}\n\nTwo.");
    let twice = format!("Seven.\n\n{FLOW}\n\nSeven.\n\n{FLOW}\n\nSeven.");
    assert_eq!(after(&old, &twice), Resolution::Ambiguous { count: 2 });
}

#[test]
fn an_instruction_about_an_image_is_one() {
    let mut m = text(PICTURE);
    m.all();
    m.press("media-md-goal-p0-ask");
    m.w.type_text("Draw it anew");
    m.w.rt
        .update(|s, _| s.composer.as_mut().unwrap().kind = MessageKind::Instruction);
    m.w.key(
        Key::Enter,
        Mods {
            cmd: true,
            ..Mods::default()
        },
    );
    assert!(matches!(
        m.w.last_op().unwrap().kind,
        Kind::Ask {
            kind: MessageKind::Instruction,
            ..
        }
    ));
}
