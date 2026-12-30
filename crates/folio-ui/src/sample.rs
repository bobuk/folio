//! A sample document for the demo and the tests: two text blocks, a decision that waits for the
//! person, a thread with an answer, a thread with a suggestion, and a question still waiting.
//! Built by ops, as an agent and a person would.

pub mod design;
pub mod media;

use folio_core::{
    Attrs, Author, CharRange, Content, Decision, DecisionOption, Document, Kind, MessageKind, NewBlock, Op, Policy,
    Section, ThreadId, Tldr, WaitReason, apply,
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
        id: None,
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
            kind: MessageKind::Question,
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
            kind: MessageKind::Question,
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
            kind: MessageKind::Question,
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

/// CM.app's fake Draft (`crates/cm-app/src/fake_draft.rs`) in folio: the same blocks, decisions
/// and thread, to put the two windows side by side.
pub fn cm_draft() -> Document {
    let p = Policy::cm();
    let mut d = Document::default();
    d.meta.title = Some("Память проекта: хранилище и поиск".into());
    let step = |d: &mut Document, op: Op| *d = apply(d, op, &p).expect("sample op").document;
    let in_section = |id: &str, section, words: &str| NewBlock {
        section: Some(section),
        heading: None,
        ..text(id, "", words)
    };
    let decision =
        |id: &str, question: &str, options: [(&str, &str); 2], chosen: Option<usize>, waits: Option<WaitReason>| {
            NewBlock {
                id: id.into(),
                section: Some(Section::What),
                heading: None,
                attrs: Attrs::default(),
                depends_on: vec![],
                content: Content::Decision(Decision {
                    question: question.into(),
                    options: options.iter().map(|(l, t)| option(l, t)).collect(),
                    chosen,
                    own: None,
                    recommended: Some(0),
                    reason: if waits.is_some() {
                        "В репозитории уже 3844 файла истории: это шум в каждом коммите.".into()
                    } else {
                        String::new()
                    },
                    decided_by: Author::Agent,
                    confirmed_at: None,
                    waits,
                    product: waits.is_some(),
                }),
            }
        };
    let goal = "У каждого Проекта своё хранилище памяти с **поиском по словам** в любой форме.";
    step(
        &mut d,
        Op::agent(Kind::Write {
            tldr: Tldr {
                decided: "Хранилище на Проект, поиск по формам слов, записи на английском.".into(),
                from_you: Some("Выбери, где хранить историю Доски.".into()),
                risk: None,
            },
            blocks: vec![
                in_section("goal", Section::Goal, goal),
                decision(
                    "where",
                    "Где хранить историю Доски?",
                    [
                        (
                            "В хранилище daemon",
                            "История хранится в данных daemon и ищется в окне Памяти.",
                        ),
                        ("В репозитории", "История выгружается в репозиторий вместе с памятью."),
                    ],
                    None,
                    Some(WaitReason::Scope),
                ),
                decision(
                    "lang",
                    "На каком языке записи?",
                    [
                        ("Английский", "Записи на английском, окно Памяти показывает перевод."),
                        ("Язык человека", "Записи на языке человека, агенты читают как есть."),
                    ],
                    Some(0),
                    None,
                ),
                in_section("how", Section::What, CM_HOW),
                in_section(
                    "bounds",
                    Section::Bounds,
                    "Без векторного поиска и без правки памяти с телефона.",
                ),
                in_section(
                    "check",
                    Section::Check,
                    "Поиск находит «песочница» по слову «песочнице».",
                ),
            ],
        }),
    );
    let t = ThreadId::from_number(1).expect("id");
    step(
        &mut d,
        Op::person(Kind::Ask {
            thread: Some(t.clone()),
            block: "goal".into(),
            range: range_of(goal, "У каждого"),
            text: "А общий поиск по всем Проектам?".into(),
            kind: MessageKind::Question,
        }),
    );
    step(
        &mut d,
        Op::agent(Kind::Answer {
            thread: t,
            to: None,
            text: "Пока нет: память у каждого Проекта своя.".into(),
        }),
    );
    d
}

/// The block of CM's fake Draft with the Markdown a Draft can hold.
const CM_HOW: &str = "**Как устроено.** Хранилище — файл SQLite в данных daemon:

- запись — решение или Spec области;
- поиск по [формам слов](https://snowballstem.org) и их английскому.

Проверить: `cm memory search --project 1 песочница`.

| Поле | Что в нём | Пример |
|---|---|---|
| key | ключ записи | d-0332 |
| short | коротко, для промпта агента | Подписи корешков шрифтом IBM Plex Sans Condensed SemiBold прописными |";
