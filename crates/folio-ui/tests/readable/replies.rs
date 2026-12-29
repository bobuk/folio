//! A comment on words of a message is a reply in the same thread about these words.

use folio_core::{Kind, MessageId, Op};
use folio_ui::Host;
use rstest::rstest;
use rune::Key;

use crate::common::*;
use crate::held::MediaWin;
use crate::scenes;

fn last(m: &MediaWin, thread: u32) -> folio_core::Message {
    let d = m.w.host.document();
    let t = d.threads.iter().find(|t| t.id == tid(thread)).unwrap();
    t.messages.last().unwrap().clone()
}

#[test]
fn words_of_an_answer_are_quoted_in_the_reply_under_it() {
    let mut m = scenes::full();
    m.w.drag_words("msg-t0001.2", "с любым агентом", 0);
    m.w.comment();
    assert!(m.w.words("reply-quote-t0001").contains("с любым агентом"));
    m.w.type_text("И с локальным?");
    m.w.cmd(Key::Enter);
    let said = last(&m, 1);
    assert_eq!(said.text, "И с локальным?");
    let words = said.selected.expect("the words");
    assert_eq!(
        (words.text.as_str(), words.of),
        ("с любым агентом", Some(MessageId::new(tid(1), 2)))
    );
    // The person sees what the reply is about.
    m.rest();
    assert!(m.w.words("quoted-t0001.3").contains("с любым агентом"));
}

#[test]
fn the_quote_of_a_reply_can_be_taken_away_and_the_typed_words_stay() {
    let mut m = scenes::full();
    m.w.drag_words("msg-t0001.2", "с любым агентом", 0);
    m.w.comment();
    m.w.type_text("Почему?");
    m.w.click("drop-quote-t0001");
    assert!(!m.w.has("reply-quote-t0001"));
    m.w.click("send-reply-t0001");
    let said = last(&m, 1);
    assert_eq!((said.text.as_str(), said.selected), ("Почему?", None));
}

#[test]
fn words_of_a_closed_thread_become_a_new_question_on_its_block() {
    let h = scenes::host();
    h.apply(Op::person(Kind::CloseThread { thread: tid(1) })).unwrap();
    let mut m = scenes::over(h, (980.0, 4200.0));
    m.w.press("thread-t0001");
    m.rest();
    m.w.drag_words("msg-t0001.2", "с любым агентом", 0);
    m.w.comment();
    m.w.type_text("С каким?");
    m.w.cmd(Key::Enter);
    let d = m.w.host.document();
    let t = d.threads.last().unwrap();
    assert_eq!((t.id.clone(), t.block()), (tid(5), "goal"));
    let words = t.messages[0].selected.clone().expect("the words");
    assert_eq!(words.text, "с любым агентом");
    assert_eq!(words.of, Some(MessageId::new(tid(1), 2)));
}

/// Short words of each text a message is drawn in: its paragraphs, items, cells and code, and what
/// stands after an image or a formula in one line.
#[rstest]
#[case::paragraphs("Коротко.\n\nДа, это так.", &["Коротко", "Да"])]
#[case::a_quote("Коротко.\n\n> Нет", &["Нет"])]
#[case::code("Коротко.\n\n```\ncode = cups\n```", &["cups"])]
#[case::a_table("| Имя | Вес |\n|---|---|\n| чай | два |", &["Имя", "два"])]
#[case::a_list_alone("- SQLite\n- Да", &["SQLite", "Да"])]
#[case::one_item("- Да", &["Да"])]
#[case::an_image_in_a_line("Вот ![A cup](images/none.png) Да", &["Вот", "Да"])]
#[case::a_formula_in_a_line("Вот $$x^2$$ Да", &["Вот", "Да"])]
fn short_words_at_the_start_of_any_text_of_a_message_are_commented(#[case] message: &str, #[case] words: &[&str]) {
    let h = scenes::host();
    let (thread, to, text) = (tid(1), None, message.into());
    h.apply(Op::agent(Kind::Answer { thread, to, text })).unwrap();
    let mut m = scenes::over(h, (980.0, 1400.0));
    for words in words {
        m.w.rt.update(|_, tx| tx.clear_text_selection());
        m.frames(2);
        m.w.drag_words("msg-t0001.3", words, 0);
        // An item of a list is copied with its mark.
        assert!(m.w.rt.selected_text().is_some_and(|t| t.ends_with(words)));
        assert!(m.w.has("selection-comment"), "no comment on «{words}»");
        let at = m.w.middle("msg-t0001.3", words, 0);
        assert_eq!(m.w.menu_at(at), [text_of("comment"), text_of("copy")], "«{words}»");
        m.w.rt.resolve_popup(Some("comment")).unwrap();
        m.frames(3);
        let quote = m.w.words("reply-quote-t0001");
        assert_eq!(quote.trim(), format!("«{words}»"));
        m.w.click("drop-quote-t0001");
    }
}
