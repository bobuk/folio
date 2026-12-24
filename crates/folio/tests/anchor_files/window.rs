//! The window over a file whose threads lost their words: it writes nothing by itself, and what
//! the person chose in it is there when the file is opened again.

use folio_ui::{Lang, Options, Window};
use rune::{App, Env, Runtime};

use super::*;

struct Win {
    rt: Runtime<Window>,
    t: f64,
}

fn window(d: &Desk) -> Win {
    let host = FileHost::new(&d.file);
    let options = Options {
        lang: Lang::En,
        ..Options::default()
    };
    let rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(host, options, || 1_000_000))
        .headless_runtime((1300.0, 1600.0), Env::new(true, 1.0));
    let mut w = Win { rt, t: 0.0 };
    w.rt.frame(0.0);
    w.settle();
    w
}

impl Win {
    fn settle(&mut self) {
        for _ in 0..2 {
            self.t += 2.0;
            self.rt.frame(self.t);
        }
    }

    fn press(&mut self, key: &str) {
        self.settle();
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
    }

    /// Selects `words` in the first text drawn under `key`.
    fn select(&mut self, key: &str, words: &str) {
        let els = self.rt.elements();
        let inside = |e: &&rune::ElementInfo| e.path.split('/').any(|p| p == key);
        let mut texts = els
            .iter()
            .filter(inside)
            .filter_map(|e| Some((e.path.clone(), e.text.as_ref()?)));
        let (path, text) = texts.find(|(_, t)| t.contains(words)).expect("the words are drawn");
        let at = text.find(words).unwrap();
        let range = at..at + words.len();
        self.rt.update(move |_, tx| tx.select_text(path, range));
        self.settle();
    }

    fn rect(&self, key: &str) -> [f32; 4] {
        let els = self.rt.elements();
        let e = els.iter().find(|e| e.key.as_deref() == Some(key));
        e.unwrap_or_else(|| panic!("no element `{key}`")).rect
    }

    /// «Accept» of the suggestion works.
    fn accepts(&self) -> bool {
        let els = self.rt.elements();
        !els.iter()
            .find(|e| e.key.as_deref() == Some("accept-s0001"))
            .unwrap()
            .disabled
    }
}

#[test]
fn the_window_shows_a_moved_thread_at_its_words_and_writes_nothing() {
    let d = desk();
    assert!(window(&d).accepts());
    d.move_words();
    let before = std::fs::read(&d.file).unwrap();
    let mut w = window(&d);
    assert!(
        w.rect("card-t0001")[1] >= w.rect("block-b")[1],
        "the card is at the old block"
    );
    assert!(!w.accepts(), "the suggestion was made for the other block");
    w.press("accept-s0001");
    assert_eq!(std::fs::read(&d.file).unwrap(), before);
    // A save writes the move down; the next window reads it and the suggestion stays stale.
    d.apply(reply("Save it."));
    let w = window(&d);
    assert_eq!(d.doc().threads[0].block(), "b");
    assert!(d.text().contains("status=stale") && !w.accepts());
}

#[test]
fn a_place_chosen_in_the_window_is_there_after_the_file_is_opened_again() {
    let edit = |d: &Desk| d.by_hand(HOME, "The baker waits.");
    let cases = [
        ("md-b", "at seven", "b", None),
        ("part-option_text-1-d", "recycled", "d", Some(PartKind::OptionText)),
    ];
    for (key, words, block, part) in cases {
        let d = desk();
        edit(&d);
        let (was, before) = (d.doc().threads[0].clone(), d.text());
        let mut w = window(&d);
        w.press("reattach-t0001");
        w.select(key, words);
        assert_eq!(d.text(), before, "the file waits for the answer");
        w.press("reattach-confirm");
        drop(w);

        let now = d.doc();
        let t = &now.threads[0];
        assert_eq!((t.block(), t.anchor.quote.as_str()), (block, words));
        assert_eq!(t.anchor.part.as_ref().map(|p| p.kind), part);
        assert!(now.find(&t.anchor).target().is_some());
        assert_eq!((&t.messages, t.state), (&was.messages, was.state));
        assert_eq!(t.suggestions[0].status, SuggestionStatus::Stale);
        let w = window(&d);
        assert!(!w.accepts());
        w.rect("quote-t0001");
    }
}

#[test]
fn an_edit_by_hand_between_the_choice_and_the_answer_leaves_the_file_as_it_is() {
    let d = desk();
    d.by_hand(HOME, "The baker waits.");
    let mut w = window(&d);
    w.press("reattach-t0001");
    w.select("md-b", "at seven");
    // The window has not read this yet: the host checks the words against the file.
    d.by_hand("at seven.", "at eight, not at seven.");
    let before = d.text();
    w.press("reattach-confirm");
    assert_eq!(d.text(), before);
    assert_eq!(d.doc().threads[0].block(), "a");
    w.rect("reattach-refused");
}
