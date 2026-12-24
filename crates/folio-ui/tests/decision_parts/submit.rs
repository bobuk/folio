//! From the picked words to the thread: the question is checked against the document when it is
//! sent, a refused one keeps its text, and the thread shows its part and paints its quote.

use std::sync::{Arc, Mutex};

use folio_core::{Changes, Error, MessageId, ThreadId};
use folio_ui::{Host, Notify, Snapshot};
use rune::Key;

use super::*;

/// A host whose document changes by `before` just before it applies the window's next op: the
/// window has not seen that change.
struct Raced {
    host: MemoryHost,
    before: Arc<Mutex<Option<Op>>>,
}

impl Host for Raced {
    fn snapshot(&self) -> Snapshot {
        self.host.snapshot()
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        if let Some(first) = self.before.lock().unwrap().take() {
            self.host.apply(first)?;
        }
        self.host.apply(op)
    }

    fn watch(&self, notify: Notify) {
        self.host.watch(notify);
    }

    fn decision_parts(&self) -> bool {
        true
    }
}

/// A plain decision: every change of it is easy to read.
fn plain() -> Document {
    let mut d = decision(
        "Where do notes live?",
        vec![
            option("SQLite", "All notes in one file"),
            option("Files", "Many small notes on disk"),
            option("Paper", "A shelf"),
        ],
    );
    d.reason = "Copying notes is easy.".into();
    document(d)
}

/// The window with a question typed on `words` of a part.
fn typed(mut w: Win, kind: PartKind, option: Option<usize>, words: &str) -> Win {
    w.pick_words(&key(kind, option), words, 0);
    assert_eq!(w.quote().as_deref(), Some(words));
    w.write("why these?");
    w
}

fn refused(w: &Win) {
    assert!(w.host.document().threads.is_empty(), "the question went to other words");
    let c = w.rt.state.composer.as_ref().expect("the question is lost");
    assert_eq!(c.edit.text, "why these?");
    assert!(w.has("ask-refused"));
}

/// The thread's words as its part has them now.
fn asked(w: &Win) -> (String, Option<usize>) {
    let doc = w.host.document();
    let b = doc.block("store").unwrap();
    let t = doc.threads.last().expect("no thread");
    let part = t.anchor.part.as_ref().expect("no part");
    let folio_core::Resolution::Resolved { start, end } = b.resolve(&t.anchor) else {
        panic!("{:?}", b.resolve(&t.anchor))
    };
    let text = b.anchored_text(&t.anchor).unwrap();
    let options = &b.content.decision().unwrap().options;
    (
        text.chars().skip(start).take(end - start).collect(),
        part.option
            .as_ref()
            .map(|id| options.iter().position(|o| o.id.as_ref() == Some(id)).unwrap()),
    )
}

/// The words went away while the question was typed: in the window's own time (it has seen the
/// change), or between its last look and the host's work.
#[test]
fn a_question_on_words_that_are_gone_is_refused_and_keeps_its_text() {
    for late in [false, true] {
        for (kind, i) in [
            (PartKind::Question, None),
            (PartKind::OptionText, Some(1)),
            (PartKind::Reason, None),
        ] {
            let host = MemoryHost::new(plain(), Policy::standalone()).with_decision_parts();
            let before = Arc::new(Mutex::new(None));
            let raced = Raced {
                host: host.clone(),
                before: before.clone(),
            };
            let mut w = typed(open_over(raced, host, None, SIZE), kind, i, "notes");
            // «notes» stays in every other part.
            let change = revise(&w.host.document(), |d| match kind {
                PartKind::Question => d.question = "Where do they live?".into(),
                PartKind::Reason => d.reason = "Copying is easy.".into(),
                _ => d.options[1].text = "Many small files on disk".into(),
            });
            if late {
                *before.lock().unwrap() = Some(change);
            } else {
                w.host.apply(change).unwrap();
                w.settle();
            }
            w.cmd(Key::Enter);
            refused(&w);
        }
    }
}

#[test]
fn a_question_follows_its_words_when_the_text_around_them_changed() {
    let mut w = typed(opened(plain()), PartKind::Question, None, "notes");
    let change = revise(&w.host.document(), |d| {
        d.question = "In what place, now, do notes live?".into();
        d.options.swap(0, 1);
    });
    w.host.apply(change).unwrap();
    w.settle();
    w.cmd(Key::Enter);
    assert_eq!(asked(&w), ("notes".into(), None));
}

#[test]
fn a_question_on_an_option_goes_with_it_to_its_new_place() {
    let mut w = typed(opened(plain()), PartKind::OptionText, Some(1), "notes");
    let change = revise(&w.host.document(), |d| d.options.swap(0, 1));
    w.host.apply(change).unwrap();
    w.settle();
    w.cmd(Key::Enter);
    assert_eq!(asked(&w), ("notes".into(), Some(0)));
    assert_eq!(now(&w).options[0].label, "Files");
}

#[test]
fn a_question_on_a_removed_option_is_refused() {
    let mut w = typed(opened(plain()), PartKind::OptionText, Some(1), "notes");
    let change = revise(&w.host.document(), |d| {
        d.options.remove(1);
    });
    w.host.apply(change).unwrap();
    w.settle();
    w.cmd(Key::Enter);
    refused(&w);
}

#[test]
fn a_refused_question_takes_other_words_and_keeps_its_text() {
    let mut w = typed(opened(plain()), PartKind::Reason, None, "notes");
    let change = revise(&w.host.document(), |d| d.reason = "Copying is easy.".into());
    w.host.apply(change).unwrap();
    w.settle();
    w.cmd(Key::Enter);
    refused(&w);
    w.pick_words(&key(PartKind::Question, None), "live", 0);
    let c = w.rt.state.composer.as_ref().unwrap();
    assert_eq!((c.anchor.quote.as_str(), c.edit.text.as_str()), ("live", "why these?"));
    // The selection took the focus from the field.
    w.key(Key::Tab, Default::default());
    w.cmd(Key::Enter);
    assert_eq!(asked(&w), ("live".into(), None));
}

/// The bytes of colour in the picture of an element.
fn picture(w: &mut Win, key: &str) -> Vec<u8> {
    w.rt.capture_subtree_pixels(key).unwrap().rgba().to_vec()
}

#[test]
fn a_thread_paints_its_quote_in_its_part_alone_and_names_the_part() {
    for (kind, option, _) in PARTS {
        let mut w = opened(store(true));
        w.rt.update(|s, _| s.options.lang = folio_ui::Lang::En);
        w.settle();
        let keys: Vec<String> = PARTS.iter().map(|&(k, o, _)| key(k, o)).collect();
        let clean: Vec<_> = keys.iter().map(|k| picture(&mut w, k)).collect();
        w.pick_words(&key(kind, option), "second", 0);
        w.write("why?");
        w.cmd(Key::Enter);
        w.settle();
        for (k, was) in keys.iter().zip(&clean) {
            let painted = &picture(&mut w, k) != was;
            assert_eq!(painted, *k == key(kind, option), "{kind}: the picture of {k}");
        }
        let line = w.says("part-of-t0001");
        let says = match kind {
            PartKind::Question => "in the question",
            PartKind::OptionLabel => "in the name of option",
            PartKind::OptionText => "in option",
            PartKind::Own => "in your own answer",
            _ => "in the reason",
        };
        assert!(line.starts_with(says), "{line}");
    }
}

#[test]
fn a_thread_whose_words_are_gone_or_doubled_says_so_and_paints_nothing() {
    for (now_reads, says) in [
        ("Copying is easy.", "not in the decision any more"),
        ("Many notes, old notes.", "2"),
    ] {
        let mut w = typed(opened(plain()), PartKind::Reason, None, "notes");
        w.rt.update(|s, _| s.options.lang = folio_ui::Lang::En);
        w.cmd(Key::Enter);
        assert_eq!(w.says("part-of-t0001"), "in the reason");
        let change = revise(&w.host.document(), |d| d.reason = now_reads.into());
        w.host.apply(change).unwrap();
        w.settle();
        let line = w.says("part-of-t0001");
        assert!(line.contains(says), "{line}");
        let with = picture(&mut w, &key(PartKind::Reason, None));
        w.host
            .apply(Op::person(Kind::CloseThread {
                thread: ThreadId::from_number(1).unwrap(),
            }))
            .unwrap();
        w.settle();
        assert!(
            with == picture(&mut w, &key(PartKind::Reason, None)),
            "painted somewhere"
        );
    }
}

#[test]
fn an_answer_shows_in_the_thread_of_the_part() {
    let mut w = typed(opened(plain()), PartKind::OptionText, Some(1), "notes");
    w.cmd(Key::Enter);
    let to: MessageId = w.host.document().threads[0].messages[0].id.clone();
    w.host
        .apply(Op::agent(Kind::Answer {
            thread: tid(1),
            to: Some(to),
            text: "They are plain files.".into(),
        }))
        .unwrap();
    w.settle();
    assert!(w.says("thread-t0001").contains("They are plain files."));
    assert_eq!(w.host.document().threads.len(), 1);
}
