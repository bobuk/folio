//! The parts of a decision a thread may be on (SPEC §2): the question, an option's label or
//! text, the own answer, the reason. An option is named by its persistent id, never by its
//! place or its label: both change.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::{Decision, DecisionOption, OptionId};
use crate::error::Error;

/// Which part of a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    Question,
    OptionLabel,
    OptionText,
    /// The saved own answer.
    Own,
    Reason,
    /// Written by a newer folio, or broken metadata: it resolves nowhere.
    #[serde(other)]
    Unknown,
}

impl PartKind {
    /// Every part a thread may be on.
    pub const ALL: [PartKind; 5] = [
        PartKind::Question,
        PartKind::OptionLabel,
        PartKind::OptionText,
        PartKind::Own,
        PartKind::Reason,
    ];

    /// The name in files, events and JSON: the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            PartKind::Question => "question",
            PartKind::OptionLabel => "option_label",
            PartKind::OptionText => "option_text",
            PartKind::Own => "own",
            PartKind::Reason => "reason",
            PartKind::Unknown => "unknown",
        }
    }

    /// It is a part of one option, so it needs the option's id.
    pub fn of_option(self) -> bool {
        matches!(self, PartKind::OptionLabel | PartKind::OptionText)
    }
}

impl fmt::Display for PartKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for PartKind {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        PartKind::ALL
            .into_iter()
            .find(|k| k.name() == s)
            .ok_or_else(|| Error::invalid("part", format!("{s} is not a part of a decision")))
    }
}

/// The part an anchor counts its characters in.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Part {
    pub kind: PartKind,
    /// The option, for its label or text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<OptionId>,
}

impl Part {
    /// A part that is not of an option.
    pub fn of(kind: PartKind) -> Part {
        Part { kind, option: None }
    }

    pub fn option(kind: PartKind, id: OptionId) -> Part {
        Part { kind, option: Some(id) }
    }
}

/// The text of a part now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartText<'a> {
    Text(&'a str),
    /// The option is gone, or the decision has no own answer.
    Gone,
    /// This many options have the id: a broken file.
    Repeated(usize),
}

impl DecisionOption {
    /// The words of this option's part.
    pub fn part(&self, kind: PartKind) -> Option<&str> {
        match kind {
            PartKind::OptionLabel => Some(&self.label),
            PartKind::OptionText => Some(&self.text),
            _ => None,
        }
    }
}

impl Decision {
    /// The text of `part`, and of no other part.
    pub fn part_text(&self, part: &Part) -> PartText<'_> {
        match (part.kind, &part.option) {
            (PartKind::Question, None) => PartText::Text(&self.question),
            (PartKind::Reason, None) => PartText::Text(&self.reason),
            (PartKind::Own, None) => match &self.own {
                Some(own) => PartText::Text(own),
                None => PartText::Gone,
            },
            (kind, Some(id)) if kind.of_option() => {
                let mut same = self.options.iter().filter(|o| o.id.as_ref() == Some(id));
                match (same.next(), same.count()) {
                    (one, 0) => one.and_then(|o| o.part(kind)).map_or(PartText::Gone, PartText::Text),
                    (_, more) => PartText::Repeated(more + 1),
                }
            }
            _ => PartText::Gone,
        }
    }
}
