//! A decision: a question with options, a recommendation and a choice (SPEC §2).

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use super::{Author, ContentVersion, OptionId};

/// Why a decision waits for the person (CM decision 157).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitReason {
    /// It cannot be undone.
    Irreversible,
    /// It changes the scope of the work.
    Scope,
    /// The agent has no recommendation.
    #[serde(rename = "norec")]
    NoRecommendation,
}

/// One option: a short label and the words it puts into the text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DecisionOption {
    /// Its persistent id, unique in the decision: the first question on the option gives it
    /// one. It names the option through a new place, label or text, and is not content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<OptionId>,
    pub label: String,
    pub text: String,
}

/// A decision. `recommended` is never a choice: the agent's choice by its recommendation
/// is an explicit `chosen` with `decided_by = agent`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub question: String,
    /// 2 to 6 options.
    pub options: Vec<DecisionOption>,
    /// The chosen option.
    #[serde(default)]
    pub chosen: Option<usize>,
    /// The person's own answer, kept apart from the options; when set it is the answer
    /// (`chosen` keeps the option it replaced).
    #[serde(default)]
    pub own: Option<String>,
    #[serde(default)]
    pub recommended: Option<usize>,
    #[serde(default)]
    pub reason: String,
    pub decided_by: Author,
    /// The question version the person's choice was made on; a later change of the
    /// question or the options voids it.
    #[serde(default)]
    pub confirmed_at: Option<ContentVersion>,
    /// Set when the decision must wait for the person.
    #[serde(default)]
    pub waits: Option<WaitReason>,
    /// The choice changes how the product behaves (CM: it goes to memory).
    #[serde(default)]
    pub product: bool,
}

impl Decision {
    /// The words this decision puts into the text: the own answer, else the chosen
    /// option's text, else nothing.
    pub fn text(&self) -> String {
        if let Some(own) = &self.own {
            return own.clone();
        }
        self.chosen
            .and_then(|i| self.options.get(i))
            .map(|o| o.text.clone())
            .unwrap_or_default()
    }

    /// The version of the question and its options: what a person's choice is made on. An
    /// option's id does not count.
    pub fn question_version(&self) -> ContentVersion {
        ContentVersion::of(&(&self.question, &self.plain().options))
    }

    /// The decision with no option ids: its content.
    pub(crate) fn plain(&self) -> Cow<'_, Decision> {
        if self.options.iter().all(|o| o.id.is_none()) {
            return Cow::Borrowed(self);
        }
        let mut d = self.clone();
        d.options.iter_mut().for_each(|o| o.id = None);
        Cow::Owned(d)
    }

    /// Something is chosen: an option or the own answer.
    pub fn answered(&self) -> bool {
        self.chosen.is_some() || self.own.is_some()
    }

    /// The person chose, and the question and options have not changed since.
    pub fn confirmed(&self) -> bool {
        self.decided_by == Author::Person && self.confirmed_at == Some(self.question_version())
    }

    /// It must wait for the person and they have not confirmed it.
    pub fn needs_person(&self) -> bool {
        self.waits.is_some() && !self.confirmed()
    }

    /// It holds the document: it needs the person, or nothing is chosen.
    pub fn holds(&self) -> bool {
        self.needs_person() || !self.answered()
    }

    /// Records the person's choice on the current question.
    pub(crate) fn confirm_by_person(&mut self) {
        self.decided_by = Author::Person;
        self.confirmed_at = Some(self.question_version());
    }
}

/// The options `was` of a decision beside the ones it has `now`, in the order of now, a gone one
/// after what stood before it: `(then, now)`. An option is the same one by its id, else by its
/// label, else by its text, else when it stands in the place of one that went.
pub fn pair_options(was: &[DecisionOption], now: &[DecisionOption]) -> Vec<(Option<usize>, Option<usize>)> {
    type Same = fn(&DecisionOption, &DecisionOption) -> bool;
    let rules: [Same; 3] = [
        |a, b| a.id.is_some() && a.id == b.id,
        |a, b| a.label == b.label,
        |a, b| !a.text.trim().is_empty() && a.text == b.text,
    ];
    let mut then: Vec<Option<usize>> = vec![None; now.len()];
    let other = |i: usize, j: usize| was[i].id.is_some() && now[j].id.is_some() && was[i].id != now[j].id;
    let free = |then: &[Option<usize>], i: usize, j: usize| !then.contains(&Some(i)) && !other(i, j);
    for same in rules {
        for j in 0..now.len() {
            if then[j].is_none() {
                then[j] = (0..was.len()).find(|&i| free(&then, i, j) && same(&was[i], &now[j]));
            }
        }
    }
    for j in 0..now.len() {
        let place = match j.checked_sub(1) {
            None => Some(0),
            Some(before) => then[before].map(|i| i + 1),
        };
        if then[j].is_none() {
            then[j] = place.filter(|&i| i < was.len() && free(&then, i, j));
        }
    }
    let mut out: Vec<_> = then.iter().enumerate().map(|(j, i)| (*i, Some(j))).collect();
    for i in (0..was.len()).filter(|i| !then.contains(&Some(*i))) {
        let after = i.checked_sub(1).and_then(|i| out.iter().position(|p| p.0 == Some(i)));
        out.insert(after.map_or(0, |at| at + 1), (Some(i), None));
    }
    out
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn decision(chosen: Option<usize>, waits: Option<WaitReason>) -> Decision {
        Decision {
            question: "Where?".into(),
            options: vec![
                DecisionOption {
                    id: None,
                    label: "a".into(),
                    text: "Here.".into(),
                },
                DecisionOption {
                    id: None,
                    label: "b".into(),
                    text: "There.".into(),
                },
            ],
            chosen,
            own: None,
            recommended: Some(0),
            reason: String::new(),
            decided_by: Author::Agent,
            confirmed_at: None,
            waits,
            product: false,
        }
    }

    #[rstest]
    #[case(Some(0), None, false)]
    #[case(None, None, true)]
    #[case(Some(0), Some(WaitReason::Scope), true)]
    #[case(Some(0), Some(WaitReason::NoRecommendation), true)]
    fn a_decision_holds_while_it_waits_or_nothing_is_chosen(
        #[case] chosen: Option<usize>,
        #[case] waits: Option<WaitReason>,
        #[case] holds: bool,
    ) {
        assert_eq!(decision(chosen, waits).holds(), holds);
    }

    #[test]
    fn recommended_alone_is_never_a_choice() {
        let d = decision(None, None);
        assert_eq!(d.recommended, Some(0));
        assert!(!d.answered());
        assert_eq!(d.text(), "");
    }

    #[test]
    fn a_changed_question_voids_the_persons_confirmation() {
        let mut d = decision(Some(1), Some(WaitReason::Irreversible));
        d.confirm_by_person();
        assert!(!d.holds());
        d.options[1].text = "Somewhere else.".into();
        assert!(d.needs_person());
        d.confirm_by_person();
        d.reason = "a reason does not void it".into();
        d.chosen = Some(0);
        assert!(d.confirmed());
    }

    #[test]
    fn the_own_answer_is_the_text() {
        let mut d = decision(Some(0), None);
        d.own = Some("Mine.".into());
        assert_eq!(d.text(), "Mine.");
    }

    /// Options from `label:text`, or `1label:text` with id 1.
    fn options(all: &[&str]) -> Vec<DecisionOption> {
        let option = |o: &&str| {
            let id = o.chars().next().and_then(|c| c.to_digit(10));
            let (label, text) = o[usize::from(id.is_some())..].split_once(':').unwrap();
            DecisionOption {
                id: id.and_then(OptionId::from_number),
                label: label.into(),
                text: text.into(),
            }
        };
        all.iter().map(option).collect()
    }

    type Pairs = &'static [(Option<usize>, Option<usize>)];

    #[rstest]
    #[case::moved(&["a:x", "b:y"], &["b:y", "a:x"], &[(Some(1), Some(0)), (Some(0), Some(1))])]
    #[case::replaced(&["a:x", "b:y"], &["a:x", "c:z"], &[(Some(0), Some(0)), (Some(1), Some(1))])]
    #[case::gone_and_added(
        &["a:x", "b:y", "c:z"], &["a:x", "c:z", "d:w"],
        &[(Some(0), Some(0)), (Some(1), None), (Some(2), Some(1)), (None, Some(2))]
    )]
    #[case::by_id(&["1a:x", "b:y"], &["b:y", "1q:z"], &[(Some(1), Some(0)), (Some(0), Some(1))])]
    #[case::another_id(&["1a:x", "b:y"], &["2a:x", "b:y"], &[(Some(0), None), (None, Some(0)), (Some(1), Some(1))])]
    fn options_are_followed_by_what_names_them(#[case] was: &[&str], #[case] now: &[&str], #[case] want: Pairs) {
        assert_eq!(pair_options(&options(was), &options(now)), want);
    }
}
