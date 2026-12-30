//! Made-up documents for the design of the document window (SPEC §7): what fifteen reasons to wait,
//! a ready plan and an empty document look like. The example `window_design` draws them, and the
//! tests of the window measure them. They are the same at each call.

use folio_core::{
    Attrs, Author, Content, Decision, DecisionOption, Document, Kind, MessageKind, NewBlock, Op, Policy, Section,
    ThreadId, Tldr, WaitReason, apply,
};

use super::range_of;

/// How many things hold Done in [`held`], by a policy where open questions hold it.
pub const HELD: usize = 15;

const GOAL: &str = "Во дворе появится шкаф, из которого любой сосед берёт книгу и куда ставит свою. \
                    Без учёта, без ключей и без дежурных.";
const PLACE: &str = "Шкаф стоит под навесом у **второго подъезда**: там сухо, есть свет и видно из окон.";
const STEPS: &str = "1. Собрать шкаф и покрасить.\n2. Поставить под навесом и закрепить.\n3. Принести первые книги.";

/// A block of words in the section, with a heading.
fn words(id: &str, section: Section, heading: &str, text: &str) -> NewBlock {
    NewBlock {
        section: Some(section),
        ..super::text(id, heading, text)
    }
}

/// A decision of three options, the first of them advised.
fn decision(id: &str, heading: &str, question: &str, options: [&str; 3], waits: Option<WaitReason>) -> NewBlock {
    let option = |(label, text): (&str, &str)| DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    };
    NewBlock {
        id: id.into(),
        section: Some(Section::What),
        heading: Some(heading.into()),
        attrs: Attrs::default(),
        depends_on: vec![],
        content: Content::Decision(Decision {
            question: question.into(),
            options: ["а", "б", "в"].into_iter().zip(options).map(option).collect(),
            chosen: waits.is_none().then_some(0),
            own: None,
            recommended: Some(0),
            reason: "Так проще всего поддерживать.".into(),
            decided_by: Author::Agent,
            confirmed_at: None,
            waits,
            product: false,
        }),
    }
}

fn step(d: &mut Document, op: Op) {
    *d = apply(d, op, &Policy::standalone()).expect("a sample op").document;
}

/// The plan with these decisions between its first words and its steps.
fn plan(decisions: Vec<NewBlock>) -> Document {
    let mut d = Document::default();
    d.meta.title = Some("Книжный шкаф во дворе".into());
    let mut blocks = vec![
        words("goal", Section::Goal, "Зачем", GOAL),
        words("place", Section::What, "Где стоит", PLACE),
    ];
    blocks.extend(decisions);
    blocks.push(NewBlock {
        attrs: Attrs {
            classes: vec!["steps".into()],
            ..Attrs::default()
        },
        ..words("steps", Section::What, "Шаги", STEPS)
    });
    let tldr = Tldr {
        decided: "Открытый шкаф под навесом, без учёта книг.".into(),
        from_you: Some("Выбери, из чего шкаф.".into()),
        risk: None,
    };
    step(&mut d, Op::agent(Kind::Write { tldr, blocks }));
    let seen = d.blocks.iter().map(|b| b.id.clone()).collect();
    step(&mut d, Op::person(Kind::Seen { blocks: seen }));
    d
}

fn body(waits: Option<WaitReason>) -> NewBlock {
    let options = [
        "Доски и олифа: чинится чем угодно",
        "Старый холодильник с покрашенной дверцей: не боится дождя, но гудит на ветру, занимает больше места и нравится не всем соседям",
        "Готовая уличная витрина",
    ];
    decision("body", "Из чего шкаф", "Из чего сделать шкаф?", options, waits)
}

/// Nothing holds it, and its steps make tasks.
pub fn ready() -> Document {
    plan(vec![body(None)])
}

/// One choice waits for the person.
pub fn waiting() -> Document {
    plan(vec![body(Some(WaitReason::Scope))])
}

/// The person asks about these words of a block.
fn ask(d: &mut Document, block: &str, about: &str, text: &str) {
    let content = d.block(block).expect("a block").text();
    let range = range_of(&content, about);
    let thread = u32::try_from(d.threads.len() + 1).ok().and_then(ThreadId::from_number);
    let ask = Kind::Ask {
        thread,
        block: block.into(),
        range,
        text: text.into(),
        kind: MessageKind::Question,
    };
    step(d, Op::person(ask));
}

/// [`HELD`] things hold it, of all three kinds, mixed: choices of the person, blocks the agent must
/// rewrite, and questions it has not answered.
pub fn held() -> Document {
    let themes = [
        ("colour", "Цвет", "В какой цвет красить?", WaitReason::NoRecommendation),
        ("door", "Дверца", "Нужна ли дверца?", WaitReason::Scope),
        ("light", "Свет", "Подсвечивать ли полки вечером?", WaitReason::Scope),
        (
            "floor",
            "Крепление",
            "Крепить ли шкаф к плитке?",
            WaitReason::Irreversible,
        ),
        ("name", "Название", "Как подписать шкаф?", WaitReason::NoRecommendation),
    ];
    let options = [
        "Как предлагает сосед с первого этажа",
        "Как у соседнего дома",
        "Решить на месте",
    ];
    let mut decisions = vec![body(Some(WaitReason::Scope))];
    let mut texts = Vec::new();
    for (id, heading, question, why) in themes {
        decisions.push(decision(id, heading, question, options, Some(why)));
        let id = format!("{id}-more");
        let note = "Подробности появятся после выбора, вместе со списком покупок.";
        texts.push(id.clone());
        decisions.push(words(&id, Section::What, &format!("{heading}: что дальше"), note));
    }
    let mut d = plan(decisions);
    for id in &texts[..4] {
        let i = d.blocks.iter().position(|b| b.id == *id).expect("a block");
        d.blocks[i].rewrite = true;
    }
    ask(&mut d, "goal", "Без учёта", "А если книги будут только забирать?");
    ask(&mut d, "goal", "без дежурных", "Кто уберёт снег с крыши шкафа?");
    ask(&mut d, "place", "под навесом", "Навес общий или одного подъезда?");
    ask(&mut d, "steps", "первые книги", "Сколько книг нужно для начала?");
    ask(&mut d, "colour-more", "списком покупок", "Кто платит за краску?");
    d
}

/// The agent has not written anything.
pub fn empty() -> Document {
    let mut d = Document::default();
    d.meta.title = Some("Книжный шкаф во дворе".into());
    d
}
