//! A sample document for the demo and the tests: two text blocks, a decision that waits for the
//! person, a thread with an answer, a thread with a suggestion, and a question still waiting.
//! Built by ops, as an agent and a person would.

use folio_core::{
    Attrs, Author, CharRange, Content, Decision, DecisionOption, Document, Kind, NewBlock, Op, Policy, ThreadId, Tldr,
    WaitReason, apply,
};

/// The words of the first block (Markdown: the anchors count its characters).
pub const INTRO: &str = "folio хранит план вместе с его обсуждением. Человек читает **отдельным \
                         инструментом** и спрашивает прямо в тексте.";

/// The words of the second block.
pub const STORE: &str = "Документ живёт в файле Markdown рядом с кодом.\n\nАгент отвечает в том же месте, \
                         пока человек читает дальше.";

fn text(id: &str, heading: &str, words: &str) -> NewBlock {
    NewBlock {
        id: id.into(),
        section: None,
        heading: Some(heading.into()),
        attrs: Attrs::default(),
        depends_on: vec![],
        content: Content::Text { text: words.into() },
    }
}

fn option(label: &str, text: &str) -> DecisionOption {
    DecisionOption {
        label: label.into(),
        text: text.into(),
    }
}

fn name() -> NewBlock {
    NewBlock {
        id: "r1".into(),
        section: None,
        heading: Some("р1. Имя".into()),
        attrs: Attrs::default(),
        depends_on: vec![],
        content: Content::Decision(Decision {
            question: "Как назвать инструмент?".into(),
            options: vec![
                option("а", "folio — лист с пометками"),
                option("б", "quill — перо"),
                option("в", "margin — поля"),
            ],
            chosen: None,
            own: None,
            recommended: Some(0),
            reason: "Короткое имя, которого нет среди команд.".into(),
            decided_by: Author::Agent,
            confirmed_at: None,
            waits: Some(WaitReason::Scope),
            product: false,
        }),
    }
}

/// Characters of `quote` in `text`, for an Ask.
fn range_of(text: &str, quote: &str) -> Option<CharRange> {
    let at = text.find(quote)?;
    let start = text[..at].chars().count();
    Some(CharRange {
        start,
        end: start + quote.chars().count(),
    })
}

/// The sample document, by the standalone policy.
pub fn document() -> Document {
    let p = Policy::standalone();
    let mut d = Document::default();
    d.meta.title = Some("Черновики отдельным инструментом".into());
    let t = |n| ThreadId::from_number(n).expect("id");
    let step = |d: &mut Document, op: Op| *d = apply(d, op, &p).expect("sample op").document;
    step(
        &mut d,
        Op::agent(Kind::Write {
            tldr: Tldr {
                decided: "folio — отдельный инструмент: файл Markdown и окно.".into(),
                from_you: Some("Выбери имя.".into()),
                risk: None,
            },
            blocks: vec![text("goal", "Цель", INTRO), name(), text("store", "Где живёт", STORE)],
        }),
    );
    step(
        &mut d,
        Op::person(Kind::Ask {
            thread: Some(t(1)),
            block: "goal".into(),
            range: range_of(INTRO, "отдельным инструментом"),
            text: "А почему не внутри CM?".into(),
        }),
    );
    step(
        &mut d,
        Op::agent(Kind::Answer {
            thread: t(1),
            to: None,
            text: "Так им можно пользоваться и вне CM: с любым агентом.".into(),
        }),
    );
    step(
        &mut d,
        Op::person(Kind::Ask {
            thread: Some(t(2)),
            block: "store".into(),
            range: range_of(STORE, "рядом с кодом"),
            text: "Может, в отдельной папке?".into(),
        }),
    );
    let base = d.block("store").expect("store").content_version();
    step(
        &mut d,
        Op::agent(Kind::Suggest {
            thread: t(2),
            id: None,
            to: None,
            base,
            text: "в папке docs/plans".into(),
        }),
    );
    step(
        &mut d,
        Op::person(Kind::Ask {
            thread: Some(t(3)),
            block: "store".into(),
            range: range_of(STORE, "в том же месте"),
            text: "В каком именно месте?".into(),
        }),
    );
    step(
        &mut d,
        Op::person(Kind::Seen {
            blocks: vec!["goal".into(), "r1".into()],
        }),
    );
    d
}
