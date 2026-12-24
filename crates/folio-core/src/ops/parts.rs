//! Questions on one part of a decision (SPEC §2). The op brings the part as the person saw it;
//! it is checked against the document as it is now, so old coordinates never land on other
//! words, and an option gets its persistent id only when a question needs one.

use serde::{Deserialize, Serialize};

use super::{Changes, CharRange};
use crate::error::{Error, Result, Thing};
use crate::model::{Anchor, Block, Content, Decision, DecisionOption, OptionId, Part, PartKind, PartText, Resolution};

/// Words of one part of a decision, as the person saw them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartRange {
    pub part: PartKind,
    /// The option as it was seen, for its label or text: found by its id, or, while it has
    /// none, by being the same option still.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<DecisionOption>,
    /// The text of the part as it was seen.
    pub seen: String,
    /// Characters of `seen`.
    pub range: CharRange,
}

impl PartRange {
    /// Words `range` of a part of `d` that is not of an option.
    pub fn new(d: &Decision, part: PartKind, range: CharRange) -> Option<PartRange> {
        let PartText::Text(seen) = d.part_text(&Part::of(part)) else {
            return None;
        };
        Some(PartRange {
            part,
            option: None,
            seen: seen.to_string(),
            range,
        })
    }

    /// Words `range` of the label or the text of option `i` of `d`.
    pub fn of_option(d: &Decision, part: PartKind, i: usize, range: CharRange) -> Option<PartRange> {
        let o = d.options.get(i)?;
        Some(PartRange {
            part,
            seen: o.part(part)?.to_string(),
            option: Some(o.clone()),
            range,
        })
    }

    /// The anchor of the words in the part as it was seen, also when they are gone since.
    pub fn picked(&self, block: &str) -> Option<Anchor> {
        let option = self.option.as_ref().and_then(|o| o.id.clone());
        let part = Part {
            kind: self.part,
            option,
        };
        Anchor::capture_part(block, part, &self.seen, self.range.start, self.range.end)
    }

    /// Where these words are in `b` now: the option's place, if the part is of one, and the
    /// anchor (with no option id yet when the option has none).
    pub fn find(&self, b: &Block) -> Result<(Option<usize>, Anchor)> {
        let Content::Decision(d) = &b.content else {
            return Err(Error::refused("part.text", "this block is text, not a decision"));
        };
        let place = match (&self.option, self.part.of_option()) {
            (Some(o), true) => Some(option_place(d, o)?),
            (None, false) => None,
            _ => return Err(Error::refused("part.option", "a label or a text is of one option")),
        };
        let now = match place {
            Some(i) => d.options[i].part(self.part),
            None => match d.part_text(&Part::of(self.part)) {
                PartText::Text(t) => Some(t),
                _ => None,
            },
        };
        let now = now.ok_or_else(|| Error::refused("part.gone", format!("the {} is not there now", self.part)))?;
        let part = Part {
            kind: self.part,
            option: place.and_then(|i| d.options[i].id.clone()),
        };
        let CharRange { start, end } = self.range;
        let picked = Anchor::capture_part(&b.id, part.clone(), &self.seen, start, end)
            .ok_or_else(|| Error::refused("ask.range", "the range is outside the part's text"))?;
        if now == self.seen {
            return Ok((place, picked));
        }
        let moved = |why: &str| Error::refused("part.moved", format!("the {} changed: {why}", self.part));
        match picked.follow(now) {
            Resolution::Resolved { start, end } => Anchor::capture_part(&b.id, part, now, start, end)
                .map(|a| (place, a))
                .ok_or_else(|| moved("the words are not there now")),
            Resolution::Ambiguous { .. } => Err(moved("the words are there more than once")),
            _ => Err(moved("the words are not there now")),
        }
    }
}

/// The place of the option the person saw. With an id: the option with it. With none: the one
/// option that still reads the same; a changed one cannot be told, so it is refused.
fn option_place(d: &Decision, seen: &DecisionOption) -> Result<usize> {
    let mut found = (0..d.options.len()).filter(|&i| {
        let o = &d.options[i];
        match &seen.id {
            Some(id) => o.id.as_ref() == Some(id),
            None => o.label == seen.label && o.text == seen.text,
        }
    });
    match (found.next(), found.next()) {
        (Some(i), None) => Ok(i),
        (Some(_), Some(_)) => Err(Error::refused("part.option", "more than one option is this one")),
        (None, _) => Err(Error::refused("part.option", "the option changed or is not there now")),
    }
}

impl Changes {
    /// The anchor of `range` in the block now; an option with no id gets one.
    pub(super) fn part_anchor(&mut self, block: &str, range: &PartRange) -> Result<Anchor> {
        let b = self
            .document
            .block(block)
            .ok_or_else(|| Error::not_found(Thing::Block, block))?;
        let (place, mut anchor) = range.find(b)?;
        if let Some(i) = place
            && let Some(part) = &mut anchor.part
            && part.option.is_none()
        {
            part.option = Some(self.give_option_id(block, i)?);
        }
        Ok(anchor)
    }

    /// A new id for option `i`: one no option of the block has and no thread on it names, so a
    /// thread on an option that is gone never finds another one.
    fn give_option_id(&mut self, block: &str, i: usize) -> Result<OptionId> {
        let named = self
            .document
            .threads
            .iter()
            .filter(|t| t.block() == block)
            .filter_map(|t| t.anchor.part.as_ref()?.option.as_ref())
            .map(OptionId::number);
        let named: Vec<u32> = named.collect();
        let Content::Decision(d) = &mut self.block_mut(block)?.content else {
            return Err(Error::refused("part.text", "this block is text, not a decision"));
        };
        let has = d.options.iter().filter_map(|o| o.id.as_ref()).map(OptionId::number);
        let next = has.chain(named).max().map_or(1, |n| n + 1);
        let id = OptionId::from_number(next).ok_or_else(|| Error::refused("option.id", "no option ids left"))?;
        d.options[i].id = Some(id.clone());
        Ok(id)
    }
}

/// Options an agent wrote again without their ids keep them where nothing of the option
/// changed. Any other option without an id is a new one.
pub(super) fn keep_option_ids(old: Option<&Decision>, new: &mut Content) {
    let (Some(old), Content::Decision(new)) = (old, new) else {
        return;
    };
    for o in old.options.iter().filter(|o| o.id.is_some()) {
        let same = |x: &DecisionOption| x.label == o.label && x.text == o.text;
        if new.options.iter().any(|n| n.id == o.id) || old.options.iter().filter(|x| same(x)).count() != 1 {
            continue;
        }
        let mut found = new.options.iter_mut().filter(|n| same(n));
        if let (Some(n), None) = (found.next(), found.next())
            && n.id.is_none()
        {
            n.id = o.id.clone();
        }
    }
}
