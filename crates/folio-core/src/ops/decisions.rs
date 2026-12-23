//! Ops on decisions: pick, own, settle, and who may state a choice.

use super::Changes;
use crate::error::{Error, Result};
use crate::model::{Author, Content, ContentVersion, Decision};
use crate::policy::Policy;

impl Changes {
    /// Picks an option. Confirming the option already chosen changes no words: the
    /// dependents stay and the text did not change (CM keeps its plan).
    pub(super) fn pick(&mut self, id: &str, option: usize, base: Option<ContentVersion>, by: Author) -> Result<()> {
        let b = self.block_at(id, base)?;
        let Content::Decision(d) = &mut b.content else {
            return Err(Error::refused("pick.text", "this block is text, not a decision"));
        };
        if option >= d.options.len() {
            return Err(Error::refused("pick.option", "no such option"));
        }
        if by != Author::Person && d.confirmed() {
            return Err(Error::refused(
                "decision.person_decided",
                "the person decided this; only they change it",
            ));
        }
        let changed = d.chosen != Some(option) || d.own.is_some();
        d.chosen = Some(option);
        d.own = None;
        if by == Author::Person {
            d.confirm_by_person();
        } else {
            d.decided_by = by;
            d.confirmed_at = None;
        }
        self.touch(id, by);
        if changed {
            self.mark_dependents(id);
        }
        self.text_changed = changed;
        Ok(())
    }

    pub(super) fn own(&mut self, id: &str, text: String, base: Option<ContentVersion>) -> Result<()> {
        let b = self.block_at(id, base)?;
        let Content::Decision(d) = &mut b.content else {
            return Err(Error::refused("own.text", "this block is text, not a decision"));
        };
        d.own = Some(text);
        d.confirm_by_person();
        self.touch(id, Author::Person);
        self.mark_dependents(id);
        self.text_changed = true;
        Ok(())
    }

    /// Takes the `rewrite` mark from blocks that depend on decision `id`. The host says
    /// which: it knows what another choice still asks for.
    pub(super) fn settle(&mut self, id: &str, blocks: &[String]) -> Result<()> {
        if self.block_mut(id)?.content.decision().is_none() {
            return Err(Error::refused("settle.text", "this block is text, not a decision"));
        }
        let mut changed = false;
        for block in blocks {
            let b = self.block_mut(block)?;
            if !b.depends_on.iter().any(|d| d == id) {
                return Err(Error::refused(
                    "settle.unrelated",
                    format!("block {block} does not depend on {id}"),
                ));
            }
            changed |= std::mem::take(&mut b.rewrite);
        }
        self.noop = !changed;
        Ok(())
    }
}

/// Lets decision content in from `by`. The person's content is their choice. An agent's:
/// under CM's policy it is taken as it is (`decided_by = person` means confirmed, as in
/// CM); standalone, an agent cannot state the person's choice, and the person's
/// confirmation carries over only while the question and the options stay the same.
pub(super) fn admit(old: Option<&Decision>, new: &mut Content, by: Author, policy: &Policy) -> Result<()> {
    let Content::Decision(d) = new else {
        return Ok(());
    };
    if by == Author::Person || (policy.agent_states_person_choice && d.decided_by == Author::Person) {
        if d.decided_by == Author::Person {
            d.confirm_by_person();
        } else {
            d.confirmed_at = None;
        }
        return Ok(());
    }
    if d.decided_by != Author::Person {
        d.confirmed_at = None;
        return Ok(());
    }
    match old {
        Some(o) if o.decided_by == Author::Person && o.chosen == d.chosen && o.own == d.own => {
            d.confirmed_at = o.confirmed_at;
            Ok(())
        }
        _ => Err(Error::refused(
            "decision.person_only",
            "only the person makes a choice in their name",
        )),
    }
}
