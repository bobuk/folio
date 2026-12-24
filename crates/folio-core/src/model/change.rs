//! What a reader sees of a block, to compare two versions of it, and why the agent changed it.
//! Who made which change is the host's to know: a document keeps no history.

use serde::{Deserialize, Serialize};

use super::{Block, Content, Decision, DecisionOption, MessageId, OptionId, Section, pair_options};

/// How a block differs from what the person read last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Changed,
    Added,
    Removed,
}

/// A block the agent changed and the person has not read since.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockChange {
    pub block: String,
    pub kind: ChangeKind,
    /// Names this very state of the change: only this one is read when the person has read it.
    pub version: String,
    /// What the person read last, with their own changes since; in an added block only those.
    pub before: Option<Passage>,
    /// The block as it is; none for a removed one.
    pub now: Option<Passage>,
    /// Of a removed block: the last block before its place that is still there.
    pub after: Option<String>,
    pub reasons: Vec<Reason>,
}

/// The answer of a decision in words: it names an option that may be gone by now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    /// The option with this label.
    Option(String),
    /// An own answer.
    Own(String),
}

/// Why the agent changed a block, as it said itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The choice of a decision, as it was then.
    Decision {
        block: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        option: Option<OptionId>,
        choice: Choice,
    },
    /// An instruction of the person.
    Instruction(MessageId),
    Text(String),
}

/// The words of a block a reader sees: no state, no ids of other blocks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<Section>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    Text(String),
    Decision(Question),
}

/// A decision in words.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Question {
    pub question: String,
    pub options: Vec<DecisionOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended: Option<Choice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<Choice>,
    #[serde(default)]
    pub reason: String,
}

impl Passage {
    pub fn of(b: &Block) -> Passage {
        Passage {
            section: b.section,
            heading: b.heading.clone().filter(|h| !h.trim().is_empty()),
            body: Passage::body_of(&b.content),
        }
    }

    pub(crate) fn body_of(c: &Content) -> Body {
        match c {
            Content::Text { text } => Body::Text(text.clone()),
            Content::Decision(d) => Body::Decision(Question::of(d)),
        }
    }

    /// Both read the same: the same words, whatever ids the options have and in whatever order
    /// they stand.
    pub fn reads_as(&self, other: &Passage) -> bool {
        self.heading == other.heading
            && match (&self.body, &other.body) {
                (Body::Text(a), Body::Text(b)) => a == b,
                (Body::Decision(a), Body::Decision(b)) => a.reads_as(b),
                _ => false,
            }
    }
}

impl Question {
    pub fn of(d: &Decision) -> Question {
        let named = |i: Option<usize>| Some(Choice::Option(d.options.get(i?)?.label.clone()));
        Question {
            question: d.question.clone(),
            options: d.options.clone(),
            recommended: named(d.recommended),
            choice: d.own.clone().map(Choice::Own).or_else(|| named(d.chosen)),
            reason: d.reason.clone(),
        }
    }

    /// `then`, a choice among these options, is `now`, a choice among the options of `later`. An
    /// option with a new label is the same choice.
    pub fn same_choice(&self, then: &Option<Choice>, later: &Question, now: &Option<Choice>) -> bool {
        if then == now {
            return true;
        }
        let (Some(Choice::Option(a)), Some(Choice::Option(b))) = (then, now) else {
            return false;
        };
        let at = |q: &Question, label: &String| q.options.iter().position(|o| &o.label == label);
        let (Some(i), Some(j)) = (at(self, a), at(later, b)) else {
            return false;
        };
        pair_options(&self.options, &later.options).contains(&(Some(i), Some(j)))
    }

    fn reads_as(&self, other: &Question) -> bool {
        let same = |(i, j): (Option<usize>, Option<usize>)| match (i, j) {
            (Some(i), Some(j)) => {
                let (a, b) = (&self.options[i], &other.options[j]);
                a.label == b.label && a.text == b.text
            }
            _ => false,
        };
        self.question == other.question
            && self.reason == other.reason
            && pair_options(&self.options, &other.options).into_iter().all(same)
            && self.same_choice(&self.recommended, other, &other.recommended)
            && self.same_choice(&self.choice, other, &other.choice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(label: &str, text: &str) -> DecisionOption {
        DecisionOption {
            id: None,
            label: label.into(),
            text: text.into(),
        }
    }

    fn question(options: Vec<DecisionOption>, choice: &str) -> Question {
        Question {
            question: "Where?".into(),
            options,
            choice: Some(Choice::Option(choice.into())),
            ..Question::default()
        }
    }

    #[test]
    fn the_same_words_in_another_order_or_with_new_ids_read_the_same() {
        let a = question(vec![option("a", "x"), option("b", "y")], "a");
        let mut b = question(vec![option("b", "y"), option("a", "x")], "a");
        b.options[0].id = OptionId::from_number(1);
        assert!(a.reads_as(&b));
        b.reason = "why".into();
        assert!(!a.reads_as(&b));
    }

    #[test]
    fn a_choice_follows_its_option_through_a_new_label() {
        let a = question(vec![option("a", "x"), option("b", "y")], "a");
        let b = question(vec![option("in files", "x"), option("b", "y")], "in files");
        assert!(a.same_choice(&a.choice, &b, &b.choice));
        assert!(!a.reads_as(&b), "the label is new");
        let c = question(b.options.clone(), "b");
        assert!(!a.same_choice(&a.choice, &c, &c.choice));
    }
}
