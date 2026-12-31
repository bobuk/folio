//! folio's standalone window: every part of the sample, questions, picks, Done, reloads,
//! suggestions, replies, marks, keys and CM's look.

mod common;

use common::*;
use folio_core::{Author, CharRange, Content, Kind, MessageId, MessageKind, Op, Policy};
use folio_ui::{Host, MemoryHost, Motion, sample};
use rstest::rstest;
use rune::{Key, Mods};

#[test]
fn the_window_shows_every_part_of_the_document() {
    let w = window();
    for key in [
        "head",
        "tldr",
        "block-goal",
        "decision-r1",
        "waits-r1",
        "opt-r1-0",
        "rec-r1-0",
        "thread-t0001",
        "msg-t0001.2",
        "suggestion-s0001",
        "diff-s0001",
        "live-t0003",
        "mark-store",
        "mark-goal",
        "done",
        "remaining",
    ] {
        assert!(w.has(key), "no `{key}`");
    }
}

#[test]
fn a_selection_inside_bold_asks_on_its_source_characters() {
    let mut w = window();
    let drawn = "folio хранит план вместе с его обсуждением. Человек читает отдельным инструментом и \
                 спрашивает прямо в тексте.";
    let at = drawn.find("инструментом").unwrap();
    w.rt.update(move |_, tx| tx.select_text("md-goal/b0", at..at + "инструментом".len()));
    w.settle();
    w.settle();
    w.comment();
    let c = w.rt.state.composer.as_ref().expect("no composer");
    assert_eq!((c.block.as_str(), c.anchor.quote.as_str()), ("goal", "инструментом"));
    w.type_text("Каким именно?");
    w.cmd(Key::Enter);
    let start = sample::INTRO[..sample::INTRO.find("инструментом").unwrap()]
        .chars()
        .count();
    let want = Op::person(Kind::Ask {
        thread: None,
        block: "goal".into(),
        range: Some(CharRange {
            start,
            end: start + "инструментом".chars().count(),
        }),
        text: "Каким именно?".into(),
        kind: MessageKind::Question,
    });
    assert_eq!(w.last_op(), Some(want));
    assert!(w.rt.state.composer.is_none(), "⌘Enter did not send");
    assert!(w.has("thread-t0004"), "the new thread does not show");
}

#[test]
fn a_click_on_an_option_picks_it_on_its_version() {
    let mut w = window();
    let base = w.host.document().block("r1").unwrap().content_version();
    w.press("opt-r1-1");
    w.settle();
    let want = Op::person(Kind::Pick {
        block: "r1".into(),
        option: 1,
        base: Some(base),
    });
    assert_eq!(w.last_op(), Some(want));
    let doc = w.host.document();
    let Content::Decision(d) = &doc.block("r1").unwrap().content else {
        panic!("not a decision")
    };
    assert_eq!(d.chosen, Some(1));
    assert!(!w.has("waits-r1"), "a confirmed decision still waits");
}

#[test]
fn done_is_disabled_while_something_holds_it() {
    let mut w = window();
    assert!(w.disabled("done"));
    w.press("done");
    w.cmd(Key::Command('d'));
    assert!(!w.host.document().done(), "Done went through a waiting decision");
    w.press("opt-r1-0");
    w.settle();
    assert!(!w.has("remaining"), "the count of what holds it stayed");
    assert!(!w.disabled("done"));
    w.cmd(Key::Command('d'));
    assert!(w.host.document().done(), "⌘D did not finish");
    assert!(matches!(
        w.last_op().map(|o| o.kind),
        Some(Kind::Done { at: 1_000_000 })
    ));
    assert!(w.has("reopen"));
}

/// Selections at the edges of the smallest window (560 × 420): `[x, y, w, h]`.
#[rstest::rstest]
#[case::right_edge([480.0, 100.0, 60.0, 18.0])]
#[case::middle_with_no_room_on_either_side([260.0, 100.0, 40.0, 18.0])]
#[case::bottom_right([480.0, 380.0, 60.0, 18.0])]
fn the_composer_stays_inside_the_window(#[case] rect: [f32; 4]) {
    let size = (560.0, 420.0);
    let mut w = open(MemoryHost::new(sample::document(), Policy::standalone()), None, size);
    w.rt.update(|_, tx| tx.select_text("md-goal/b0", 0..5));
    w.settle();
    w.settle();
    w.rt.update(|_, tx| tx.focus("none", false));
    w.key(Key::Tab, Default::default());
    w.rt.update(move |s, _| s.composer.as_mut().expect("no composer").rect = Some(rect));
    w.settle();
    for key in ["ask-pop", "ask-field", "ask-send", "ask-cancel"] {
        let [x, y, width, height] = w.rect(key);
        assert!(
            x >= 0.0 && y >= 0.0 && x + width <= size.0 && y + height <= size.1,
            "`{key}` is outside the window: {:?}",
            [x, y, width, height]
        );
    }
    let [_, y, _, height] = w.rect("ask-pop");
    assert!(
        y >= rect[1] + rect[3] || y + height <= rect[1],
        "the composer covers the selected words"
    );
}

/// The question on a whole block stands under it in the text, not over it.
#[rstest::rstest]
#[case::cut_by_the_footer("goal")]
#[case::below_the_window("r1")]
#[case::the_last_block("store")]
fn the_page_scrolls_to_the_question_on_a_block(#[case] block: &'static str) {
    let mut w = open(
        MemoryHost::new(sample::document(), Policy::standalone()),
        None,
        (560.0, 420.0),
    );
    w.rt.update(move |s, tx| s.ask_block(block, tx));
    w.settle();
    w.settle();
    let [_, y, _, height] = w.rect("ask-inline");
    let (top, bottom) = (w.rect("page")[1], w.top("footer"));
    assert!(
        y >= top && y + height <= bottom,
        "the form at {y}..{} is outside the page {top}..{bottom}",
        y + height
    );
}

#[test]
fn a_reload_keeps_the_composer_text_and_finds_its_words_again() {
    let mut w = window();
    let at = "Документ живёт в файле Markdown ".len();
    w.rt.update(move |_, tx| tx.select_text("md-store/b0", at..at + "рядом".len()));
    w.settle();
    w.settle();
    w.comment();
    w.type_text("пишу вопрос");
    // The agent answers a question and rewrites the block above the selected words.
    let q = MessageId::new(tid(3), 1);
    w.host
        .apply(Op::agent(Kind::Answer {
            thread: tid(3),
            to: Some(q),
            text: "Под цитатой.".into(),
        }))
        .unwrap();
    let base = w.host.document().block("store").unwrap().content_version();
    let text = format!("Коротко. {}", sample::STORE);
    w.host
        .apply(Op::agent(Kind::Revise {
            block: "store".into(),
            base,
            content: Content::Text { text },
            depends_on: None,
            heading: None,
        }))
        .unwrap();
    w.frames(2);
    assert!(w.shown("msg-t0003.2") < 1.0, "the answer comes");
    assert_eq!(w.shown("ask-pop"), 1.0, "the open question does not come again");
    w.settle();
    assert!(w.has("msg-t0003.2"), "the answer did not show");
    let c = w.rt.state.composer.as_ref().expect("the composer closed on reload");
    assert_eq!(c.edit.text, "пишу вопрос");
    let start = "Коротко. Документ живёт в файле Markdown ".chars().count();
    assert_eq!((c.anchor.start, c.anchor.quote.as_str()), (start, "рядом"));
    assert!(
        w.has("why-s0001"),
        "a suggestion on an older text can still be accepted"
    );
    assert!(w.disabled("accept-s0001"));
}

#[test]
fn an_accepted_suggestion_rewrites_its_words() {
    let mut w = window();
    assert!(!w.disabled("accept-s0001"));
    w.tap("accept-s0001");
    w.frames(1);
    let doc = w.host.document();
    let text = doc.block("store").unwrap().text();
    assert!(text.contains("в файле Markdown в папке docs/plans."), "{text}");
    assert_eq!(doc.block("store").unwrap().author, Author::Person);
    // The new words are there at once, and the old ones close up before them in 180 ms.
    assert!(w.words("md-store").contains("в папке docs/plans"));
    w.frames(2);
    let width = |w: &Win| w.rect("accept-old")[2];
    let first = width(&w);
    w.frames(3);
    assert!(
        width(&w) < first && w.shown("accept-old") < 1.0,
        "{} of {first}",
        width(&w)
    );
    w.frames(8);
    assert!(!w.has("accept-old") && w.rests());
}

/// The words changed since the agent offered it: the acceptance is refused, and nothing looks
/// like a success.
#[test]
fn a_refused_suggestion_keeps_the_words_and_shows_no_success() {
    let mut w = window();
    let block = w.host.document().block("store").cloned().unwrap();
    let text = format!("Коротко. {}", block.text());
    let id = w
        .host
        .document()
        .threads
        .iter()
        .flat_map(|t| &t.suggestions)
        .next()
        .unwrap()
        .id
        .clone();
    let revise = Kind::Revise {
        block: "store".into(),
        base: block.content_version(),
        content: Content::Text { text: text.clone() },
        depends_on: None,
        heading: None,
    };
    w.host.apply(Op::agent(revise)).unwrap();
    w.settle();
    let ops = w.host.applied().len();
    w.rt.update(move |s, _| s.accept(&id));
    for _ in 0..12 {
        w.frames(1);
        assert!(!w.has("accept-old"));
    }
    assert_eq!(
        (w.host.applied().len(), w.host.document().block("store").unwrap().text()),
        (ops, text)
    );
    assert!(w.rt.state.error.is_some(), "the window says why");
}

/// Both wishes hold at once, also in the middle of what moves; the system's is over the host's.
#[rstest]
fn reduce_motion_ends_a_transition_at_once_and_the_next_one_does_not_start(#[values(true, false)] system: bool) {
    let mut w = window();
    w.settle();
    w.tap("ask-goal");
    w.frames(3);
    assert!(w.shown("ask-inline") < 1.0 && w.wants_frames());
    match system {
        true => w.rt.set_system_reduced_motion(true),
        false => w.host.set_motion(Motion::Still),
    }
    w.frames(1);
    assert_eq!((w.shown("ask-inline"), w.rt.state.motion()), (1.0, Motion::Still));
    assert!(w.rests());
    w.tap("accept-s0001");
    w.frames(1);
    assert!(!w.has("accept-old") && w.words("md-store").contains("в папке docs/plans"));
    assert!(w.rests());
    // Back again: the system's wish goes, and the host's is still there.
    w.rt.set_system_reduced_motion(false);
    w.frames(1);
    let want = if system { Motion::Lively } else { Motion::Still };
    assert_eq!(w.rt.state.motion(), want);
}

/// Threads beside their words where there is room, and under their block where there is none.
#[rstest]
#[case::wide((1300.0, 900.0), true)]
#[case::narrow((560.0, 900.0), false)]
fn a_question_and_its_answer_come_beside_their_words_and_the_field_takes_the_first_letter(
    #[case] size: (f32, f32),
    #[case] beside: bool,
) {
    let h = beside::host(beside::texts(&[("one", "Some words here."), ("two", "Other words.")]));
    let mut w = beside::opened(&h, size);
    w.settle();
    // The field of a question: the first letter goes into it before it stands.
    w.tap("ask-one");
    w.frames(2);
    let field = |w: &Win| w.rt.state.composer.as_ref().map(|c| c.edit.text.clone());
    assert!(w.shown("ask-inline") < 1.0, "it is still on its way");
    w.rt.key(rune::KeyEvent {
        key: Key::Text("П".into()),
        mods: Mods::default(),
    });
    w.frames(1);
    assert_eq!(field(&w).as_deref(), Some("П"));
    w.ms(200);
    assert_eq!(w.shown("ask-inline"), 1.0);

    let t = beside::ask(&h, "two", Some("Other"));
    let thread = format!("thread-{t}");
    w.frames(2);
    let ([x, ..], shown) = w.rt.presented(&thread).unwrap();
    assert!(shown < 1.0);
    w.ms(200);
    assert_eq!(w.shown(&thread), 1.0);
    let [end, y, _, high] = w.rect(&thread);
    assert!(x < end, "it comes from the side of its words");
    let line = w.line("Other words.");
    match beside {
        true => assert!(end >= line[0] + line[2], "beside the words"),
        false => assert!(y >= line[1] + line[3] && high > 0.0, "under them"),
    }
    // The answer comes into its thread, which stands, as does the typed question.
    agent(
        &w,
        Kind::Answer {
            thread: t.clone(),
            to: None,
            text: "So.".into(),
        },
    );
    w.frames(2);
    assert!(w.shown(&format!("msg-{t}.2")) < 1.0);
    assert_eq!((w.shown(&thread), w.shown("ask-inline")), (1.0, 1.0));
    assert_eq!(field(&w).as_deref(), Some("П"));
    w.ms(600);
    assert_eq!(w.shown(&format!("msg-{t}.2")), 1.0);
}

#[test]
fn a_reply_goes_to_its_thread_and_a_closed_thread_folds() {
    let mut w = window();
    w.rt.update(|s, _| *s.field(Some(&tid(1))) = rune::TextEdit::new("Понятно, спасибо."));
    w.press("send-reply-t0001");
    assert_eq!(
        w.last_op(),
        Some(Op::person(Kind::Reply {
            thread: tid(1),
            text: "Понятно, спасибо.".into(),
            kind: MessageKind::Question,
        }))
    );
    w.press("close_thread-t0001");
    assert!(!w.has("msg-t0001.1"), "a closed thread stays open");
    w.press("thread-t0001");
    assert!(w.has("msg-t0001.1"), "a press did not unfold it");
}

#[test]
fn marks_on_the_margin_go_when_the_person_looked() {
    let mut w = window();
    assert!(w.has("mark-goal") && w.has("mark-store"));
    w.press("seen-all");
    assert!(!w.has("mark-goal") && !w.has("mark-store"), "the marks stayed");
    w.host
        .apply(Op::agent(Kind::Answer {
            thread: tid(3),
            to: None,
            text: "Новый ответ.".into(),
        }))
        .unwrap();
    w.settle();
    assert!(w.has("mark-store"), "a new answer has no mark");
}

#[test]
fn cmd_w_closes_the_window() {
    let mut w = window();
    w.cmd(Key::Command('w'));
    assert_eq!(w.rt.take_shell_request(), Some(rune::Shell::Close));
}

#[test]
fn the_window_follows_cms_look_while_it_is_open() {
    use folio_ui::{LookChoice, Mode, Saved, ThemeId};
    let mut w = window();
    assert_eq!(w.rt.state.cm, Saved::default(), "no look from the host: CM's defaults");
    let nord = Saved {
        theme: ThemeId::Nord,
        lang: "ru".into(),
        mode: Mode::Dark,
        size: 17,
    };
    w.host.set_look(Some(nord.clone()));
    w.settle();
    assert_eq!(w.rt.state.cm, nord, "the window did not take CM's new look");
    let s = &w.rt.state;
    assert_eq!(s.options.look.over(&s.cm), (ThemeId::Nord, Mode::Dark, 17));
    assert!(w.has("block-goal"), "the window does not draw in the new look");
    // A choice on the command line stays over CM's look.
    w.rt.update(|s, _| {
        s.options.look = LookChoice {
            theme: Some(ThemeId::Gruvbox),
            ..LookChoice::default()
        }
    });
    w.settle();
    let s = &w.rt.state;
    assert_eq!(s.options.look.over(&s.cm), (ThemeId::Gruvbox, Mode::Dark, 17));
    assert!(w.has("block-goal"));
}
