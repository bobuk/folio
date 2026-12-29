//! Many comments hold to one place: a heading, a selection over two blocks and the button «Спросить»
//! all stand at a block or at its first words. Each unsent one keeps its own words.

use super::*;

/// Ways to begin a question that holds to the block `cups` or to all of the block `one`.
#[derive(Clone, Copy, Debug)]
enum Way {
    Button,
    Heading,
    Words,
    TwoBlocks,
}

impl Way {
    fn begin(self, w: &mut Win) {
        match self {
            Way::Button => return w.press("ask-cups"),
            Way::Heading => w.drag_words("block-cups", "Cups", 0),
            Way::Words => w.drag_words("md-one", ONE, 0),
            Way::TwoBlocks => w.drag_over("md-one", "md-two"),
        }
        w.comment();
    }

    /// All the words that are kept with it, when its place does not say them.
    fn selected(self) -> Option<String> {
        match self {
            Way::Button | Way::Words => None,
            Way::Heading => Some("Cups".into()),
            Way::TwoBlocks => Some(format!("{ONE}\n\n{TWO}")),
        }
    }
}

fn typed(w: &Win) -> &str {
    &w.rt.state.composer.as_ref().expect("no question is open").edit.text
}

fn hide(w: &mut Win) {
    w.key(Key::Escape, Mods::default());
    assert!(w.rt.state.composer.is_none());
    // A press on words that are still selected would drag them.
    w.rt.update(|_, tx| tx.clear_text_selection());
    w.settle();
}

#[rstest]
#[case::a_heading_then_the_button(Way::Heading, Way::Button)]
#[case::the_button_then_a_heading(Way::Button, Way::Heading)]
#[case::two_blocks_then_the_first(Way::TwoBlocks, Way::Words)]
#[case::the_first_then_two_blocks(Way::Words, Way::TwoBlocks)]
fn another_question_at_the_same_place_neither_opens_nor_changes_the_first(#[case] one: Way, #[case] two: Way) {
    let host = host();
    let mut w = window(&host);
    one.begin(&mut w);
    w.type_text("first");
    hide(&mut w);
    let first = kept(&host).remove(0);
    assert_eq!(first.place.selected().map(|s| s.text.clone()), one.selected());

    two.begin(&mut w);
    assert_eq!(typed(&w), "", "the words of another question came");
    w.type_text("second");
    hide(&mut w);
    assert_eq!(kept(&host).len(), 2);
    assert_eq!(kept(&host)[0], first, "the first question changed");
    assert_eq!(kept(&host)[1].place.selected().map(|s| s.text.clone()), two.selected());

    // Each opens where it was begun, also in a new window.
    let mut w = window(&host);
    for (way, text) in [(one, "first"), (two, "second")] {
        way.begin(&mut w);
        assert_eq!(typed(&w), text);
        hide(&mut w);
    }

    // Sending one leaves the other.
    two.begin(&mut w);
    w.cmd(Key::Enter);
    assert_eq!(kept(&host), [first]);
    let said = host.document().threads.pop().unwrap().messages.remove(0);
    assert_eq!(
        (said.text.as_str(), said.selected.map(|s| s.text)),
        ("second", two.selected())
    );
}

#[test]
fn a_question_on_a_heading_opens_again_from_its_row_with_its_words() {
    let host = host();
    let mut w = window(&host);
    Way::Heading.begin(&mut w);
    w.type_text("Why cups?");
    hide(&mut w);
    assert!(w.words("kept-cups-0").contains("«Cups»"), "{}", w.words("kept-cups-0"));
    w.click("kept-open-cups-0");
    assert_eq!(typed(&w), "Why cups?");
    assert!(w.words("ask-quote").contains("Cups"));
    w.click("ask-drop");
    assert_eq!(kept(&host), []);
}
