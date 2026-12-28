//! A question on a part with what the window does for any question: its unsent words are kept
//! and open again on the same part, it can be an instruction, and the search finds the words of
//! the parts as they are drawn.

use folio_core::{MessageKind, PartRange};
use folio_ui::{Host, Place, Unfinished};
use rune::{Key, Mods};

use super::*;

fn host(doc: Document) -> MemoryHost {
    MemoryHost::new(doc, Policy::standalone())
        .with_decision_parts()
        .with_unfinished()
        .with_instructions()
}

fn window(host: &MemoryHost) -> Win {
    open(host.clone(), None, SIZE)
}

fn kept(host: &MemoryHost) -> Vec<Unfinished> {
    host.unfinished().unwrap().unwrap()
}

/// The words a kept question is on.
fn on(i: &Unfinished) -> &PartRange {
    match &i.place {
        Place::AskPart { words, .. } => words,
        other => panic!("not on a part: {other:?}"),
    }
}

fn typed(w: &Win) -> Option<String> {
    w.rt.state.composer.as_ref().map(|c| c.edit.text.clone())
}

fn change(w: &mut Win, f: impl FnOnce(&mut Decision)) {
    let op = revise(&w.host.document(), f);
    w.host.apply(op).unwrap();
    w.settle();
    w.settle();
}

/// Two options with the same text, and none has an id yet.
fn twins() -> Document {
    let mut d = decision("Where?", vec![option("a", "Two notes"), option("b", "Two notes")]);
    d.reason = "Both keep notes.".into();
    document(d)
}

#[test]
fn an_unsent_instruction_on_each_part_opens_again_there_and_is_sent_as_one() {
    for (kind, i, _) in PARTS {
        let host = host(store(true));
        let mut w = window(&host);
        w.pick_words(&key(kind, i), "second", 0);
        w.write("Do this");
        let mods = Mods {
            cmd: true,
            shift: true,
            ..Mods::default()
        };
        w.key(Key::Command('i'), mods);
        w.key(Key::Escape, Mods::default());
        assert!(!w.has("ask-field"), "Esc left the question open");
        w.cmd(Key::Command('w'));
        drop(w);

        let mut w = window(&host);
        w.press("kept-open-store-0");
        assert_eq!(
            (typed(&w).as_deref(), w.quote().as_deref()),
            (Some("Do this"), Some("second"))
        );
        w.cmd(Key::Enter);
        let doc = host.document();
        let t = doc.threads.last().expect("not sent");
        let part = t.anchor.part.as_ref().expect("no part");
        assert_eq!((part.kind, part.option.is_some()), (kind, i.is_some()));
        assert_eq!(t.messages[0].kind, Some(MessageKind::Instruction));
        assert_eq!(kept(&host), [], "a sent question is still kept");
    }
}

#[test]
fn the_same_words_of_two_options_with_no_id_are_two_questions() {
    let host = host(twins());
    let mut w = window(&host);
    for i in 0..2 {
        w.pick_words(&key(PartKind::OptionText, Some(i)), "notes", 0);
        assert_eq!(typed(&w).as_deref(), Some(""), "the words of the other option came");
        w.write(&format!("on {i}"));
        w.key(Key::Escape, Mods::default());
    }
    assert_eq!(kept(&host).len(), 2);
    for i in 0..2 {
        w.pick_words(&key(PartKind::OptionText, Some(i)), "notes", 0);
        assert_eq!(typed(&w), Some(format!("on {i}")), "the same words open their question");
        w.key(Key::Escape, Mods::default());
        w.key(Key::Escape, Mods::default());
        w.settle();
    }
    drop(w);
    let mut w = window(&host);
    w.press("kept-open-store-1");
    w.cmd(Key::Enter);
    let options = now(&w).options;
    let part = host.document().threads[0].anchor.part.clone().unwrap();
    assert_eq!((options[0].id.is_none(), &options[1].id), (true, &part.option));
    let left = kept(&host);
    assert_eq!((left.len(), left[0].text.as_str()), (1, "on 0"));
}

#[test]
fn a_refused_question_stays_kept_and_moves_whole_to_other_words() {
    let host = host(twins());
    let mut w = window(&host);
    w.pick_words(&key(PartKind::Reason, None), "notes", 0);
    w.write("why?");
    change(&mut w, |d| d.reason = "Both keep files.".into());
    w.cmd(Key::Enter);
    assert!(w.has("ask-refused") && host.document().threads.is_empty());
    assert_eq!(on(&kept(&host)[0]).part, PartKind::Reason);
    // Words over two parts take it: it holds to the first, and has all of them.
    let from = w.middle(&key(PartKind::OptionText, Some(0)), "Two", 0);
    let to = w.middle(&key(PartKind::Reason, None), "files", 0);
    w.drag(from, to);
    let all = kept(&host);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!((on(&all[0]).part, all[0].text.as_str()), (PartKind::OptionText, "why?"));
    let selected = host.unfinished_selections();
    assert_eq!((selected.len(), &selected[0].0), (1, &all[0].place));
    assert!(
        selected[0].1.text.contains("Two notes\nBoth keep fi"),
        "{:?}",
        selected[0].1
    );
    assert!(!w.has("ask-refused"));
}

#[test]
fn a_kept_question_whose_words_are_gone_says_so_and_what_the_part_said() {
    let host = host(twins());
    let mut w = window(&host);
    w.pick_words(&key(PartKind::OptionText, Some(1)), "notes", 0);
    w.write("why?");
    w.key(Key::Escape, Mods::default());
    change(&mut w, |d| {
        d.options[1] = option("c", "Paper");
    });
    w.press("kept-open-store-0");
    assert!(w.has("ask-refused"));
    assert!(w.words("ask-was").contains("b) Two notes"), "{}", w.words("ask-was"));
    w.cmd(Key::Enter);
    assert_eq!((host.document().threads.len(), typed(&w).as_deref()), (0, Some("why?")));
    // The block is no decision any more: the words stand on top of the page.
    drop(w);
    let mut doc = host.document();
    doc.blocks[0].content = Content::Text {
        text: "Settled.".into(),
    };
    host.set_document(doc);
    let w = window(&host);
    assert_eq!(w.words("lost-text-0"), "why?");
}

#[test]
fn a_refused_question_takes_the_words_of_a_text_too() {
    let text = Op::agent(Kind::Add {
        after: Some("store".into()),
        block: NewBlock {
            id: "after".into(),
            content: Content::Text {
                text: "Plain words".into(),
            },
            depends_on: vec![],
            section: None,
            heading: None,
            attrs: Default::default(),
        },
    });
    let doc = apply(&twins(), text, &Policy::standalone()).unwrap().document;
    for keeps in [false, true] {
        let host = match keeps {
            true => host(doc.clone()),
            false => MemoryHost::new(doc.clone(), Policy::standalone()).with_decision_parts(),
        };
        let mut w = window(&host);
        w.pick_words(&key(PartKind::Reason, None), "notes", 0);
        w.write("why?");
        change(&mut w, |d| d.reason = "Both keep files.".into());
        w.cmd(Key::Enter);
        w.pick_words("md-after", "Plain", 0);
        assert_eq!(
            (typed(&w).as_deref(), w.quote().as_deref()),
            (Some("why?"), Some("Plain"))
        );
        w.write("");
        w.cmd(Key::Enter);
        let doc = host.document();
        assert_eq!((doc.threads[0].block(), &doc.threads[0].anchor.part), ("after", &None));
    }
}

#[test]
fn the_search_finds_the_words_of_every_part_as_they_are_drawn() {
    let host = host(store(true)).with_navigation();
    let mut w = window(&host);
    let keys: Vec<String> = PARTS.iter().map(|&(k, i, _)| key(k, i)).collect();
    let picture = |w: &mut Win| -> Vec<Vec<u8>> {
        let one = |k: &String| w.rt.capture_subtree_pixels(k).unwrap().rgba().to_vec();
        keys.iter().map(one).collect()
    };
    let clean = picture(&mut w);
    w.cmd(Key::Command('f'));
    w.type_text("bold words");
    assert_eq!(w.words("search-count"), "1/5");
    for (n, (was, now)) in clean.iter().zip(picture(&mut w)).enumerate() {
        assert_ne!(*was, now, "nothing is painted in {}", keys[n]);
    }
    w.cmd(Key::Command('a'));
    w.type_text("**bold");
    assert!(
        w.words("search-count") != "1/5" && !w.has("search-hit"),
        "the marks are not words"
    );
}
