//! A comment on words of a message is a reply in the same thread about these words.

use folio_core::{Kind, MessageId, Op};
use folio_ui::Host;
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
