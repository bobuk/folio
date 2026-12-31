//! The made-up document of the motion scenes, and the words its pretend agent writes.

use folio_core::{
    Attrs, Author, Content, Decision, DecisionOption, Document, Kind, NewBlock, Op, Policy, Tldr, WaitReason, apply,
};

/// The block that changes above the words the person reads.
pub const ABOVE: &str = "roof";
/// The block the person reads; questions are about its words.
pub const READ: &str = "place";
pub const ASKED: &str = "a lamp that stays on all night";
/// The decision with room for its three options.
pub const COLOUR: &str = "colour";
/// The block the pretend agent rewrites.
pub const STEPS: &str = "steps";
/// The block whose words a suggestion changes.
pub const COST: &str = "cost";
pub const OLD: &str = "about forty hours of work";
pub const NEW: &str = "two Saturdays with six neighbours";

pub const ROOF: &str = "The roof is of corrugated steel and carries the snow of a hard winter.";
pub const ROOF_LONG: &str = "The roof is of corrugated steel and carries the snow of a hard winter. It hangs \
    over the last bicycle by forty centimetres, so the saddles stay dry in slanting rain.\n\n\
    - The gutter leads the water to the lawn, not to the path.\n\
    - The sheets lie on rubber, so that rain is quiet at night.\n\
    - Every screw has a cap: nobody tears a jacket on it.\n\n\
    A sheet can be changed alone, with two people and one ladder.";
const PLACE: &str = "The shelter stands by the north wall, between the gate and the old lime tree. It is \
    the driest corner of the yard, and it has a lamp that stays on all night. From the kitchen \
    windows one sees every bicycle, so nobody asked for a camera. The path to the gate stays wide \
    enough for a pram and for the bins on Thursday. The roots of the tree are left alone: the posts \
    stand on plates, and nothing deeper than a hand is dug.";
pub const PLAN: &str = "1. Mark the corner and move the bins.\n2. Set the posts on their plates.\n3. Lay the roof.";
pub const PLAN_NEW: &str = "1. Move the bins on Wednesday evening, after they are emptied.\n\
    2. Mark the corner with string and let it stand for a day, so that everyone walks past it once.\n\
    3. Set the posts on their plates and check them with a level.\n\
    4. Lay the roof from the wall to the path.\n5. Hang the lamp again, and invite the yard to tea.";
pub const SHORT: &str = "Yes: until six in the morning.";
pub const LONG: &str = "Yes, and it is the same lamp as now. It was moved to the wall in spring, it takes nine \
    watts, and the house already pays for it.\n\nIt shines down and not into the windows: the shade was \
    turned after the first week. If it is too bright for the ground floor, a film on the glass halves the \
    light, and the corner is still the brightest one in the yard.\n\nIf the lamp fails, the caretaker has \
    two more of the same kind on the shelf.";

fn block(id: &str, heading: &str, content: Content) -> NewBlock {
    NewBlock {
        id: id.into(),
        section: None,
        heading: Some(heading.into()),
        attrs: Attrs::default(),
        depends_on: vec![],
        content,
    }
}

fn words(id: &str, heading: &str, text: &str) -> NewBlock {
    block(id, heading, Content::Text { text: text.into() })
}

fn decision(id: &str, heading: &str, question: &str, options: [&str; 3]) -> NewBlock {
    let option = |(label, text): (&str, &str)| DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    };
    let decision = Decision {
        question: question.into(),
        options: ["a", "b", "c"].into_iter().zip(options).map(option).collect(),
        chosen: None,
        own: None,
        recommended: Some(0),
        reason: "It is the easiest to look after.".into(),
        decided_by: Author::Agent,
        confirmed_at: None,
        waits: Some(WaitReason::Scope),
        product: false,
    };
    block(id, heading, Content::Decision(decision))
}

/// Ten decisions wait in it, so that the first choice takes the count from two digits to one.
pub fn document() -> Document {
    let mut blocks = vec![
        words(
            "why",
            "Why",
            "Eleven bicycles stand in the stairwell, and the pram has no room.",
        ),
        words(ABOVE, "The roof", ROOF),
        words(READ, "Where it stands", PLACE),
        decision(
            COLOUR,
            "The colour",
            "Which colour do the posts get?",
            [
                "Dark green, as the gate",
                "Light grey, as the wall",
                "Red, so that nobody walks into them",
            ],
        ),
        words(COST, "What it costs", &cost()),
        words(STEPS, "The steps", PLAN),
        words(
            "picture",
            "How it looks",
            "![The shelter from the gate](images/picture-0.png)",
        ),
    ];
    for (i, what) in ["hooks", "gate", "bell", "bench", "map", "pump", "sign", "bins", "keys"]
        .iter()
        .enumerate()
    {
        let options = ["Yes, at once", "Later, with the paint", "No"];
        let question = format!("Do we want the {what} too?");
        blocks.push(decision(
            what,
            &format!("Small thing {}: the {what}", i + 1),
            &question,
            options,
        ));
    }
    blocks.push(words(
        "end",
        "After that",
        "The shelter is looked at once a year, in the week when the clocks change.",
    ));
    let mut d = Document::default();
    d.meta.title = Some("A bicycle shelter in the yard".into());
    let tldr = Tldr {
        decided: "a shelter for twelve bicycles by the north wall".into(),
        from_you: Some("the colour and nine small things".into()),
        risk: None,
    };
    let write = Op::agent(Kind::Write { tldr, blocks });
    let mut d = apply(&d, write, &Policy::standalone())
        .expect("the document of the scenes")
        .document;
    d.blocks.iter_mut().for_each(|b| b.seen = true);
    d
}

/// What the cost block says before a suggestion changes it.
pub fn cost() -> String {
    format!("The steel is paid from the yard's money. What is left is {OLD}, and the paint.")
}
