//! Ops on blocks: write, revise, add, remove, edit, seen (ported from CM's draft_apply.rs).

use std::collections::BTreeSet;

use super::{Changes, NewBlock};
use crate::error::{Error, Result, Thing};
use crate::model::{Author, Block, Content, ContentVersion, Section, Tldr};
use crate::policy::Policy;

impl Changes {
    pub(super) fn block_mut(&mut self, id: &str) -> Result<&mut Block> {
        self.document
            .blocks
            .iter_mut()
            .find(|b| b.id == id)
            .ok_or_else(|| Error::not_found(Thing::Block, id))
    }

    /// The block, after its precondition: it is still at version `base`.
    pub(super) fn block_at(&mut self, id: &str, base: Option<ContentVersion>) -> Result<&mut Block> {
        let b = self.block_mut(id)?;
        let now = b.content_version();
        match base {
            Some(base) if base != now => Err(Error::Stale {
                what: Thing::Block,
                id: id.to_string(),
                current: now.to_string(),
            }),
            _ => Ok(b),
        }
    }

    /// A new change of a block by `author`: the person has not seen another's change.
    pub(super) fn touch(&mut self, id: &str, author: Author) {
        if let Some(b) = self.document.blocks.iter_mut().find(|b| b.id == id) {
            b.author = author;
            b.seen = author == Author::Person;
        }
        self.touched.push(id.to_string());
    }

    /// Marks every block that depends on `changed` for the agent to rewrite.
    pub(super) fn mark_dependents(&mut self, changed: &str) {
        for b in &mut self.document.blocks {
            if b.depends_on.iter().any(|d| d == changed) {
                if !b.rewrite {
                    self.marked_rewrite.push(b.id.clone());
                }
                b.rewrite = true;
            }
        }
    }

    pub(super) fn write(&mut self, tldr: Tldr, blocks: Vec<NewBlock>, policy: &Policy) -> Result<()> {
        if self.document.agent_started() {
            if self.document.blocks.iter().any(|b| b.author == Author::Person) {
                return Err(Error::refused(
                    "write.touched",
                    "the person has changed the document; revise its blocks instead",
                ));
            }
            self.removed = self.document.blocks.drain(..).map(|b| b.id).collect();
        }
        self.document.tldr = tldr;
        for b in blocks {
            self.insert(None, b, Author::Agent, policy)?;
        }
        self.text_changed = true;
        Ok(())
    }

    pub(super) fn revise(
        &mut self,
        id: &str,
        base: ContentVersion,
        mut content: Content,
        depends_on: Option<Vec<String>>,
        heading: Option<String>,
        policy: &Policy,
    ) -> Result<()> {
        let b = self.block_at(id, Some(base))?;
        check_content(&content, policy)?;
        super::decisions::admit(b.content.decision(), &mut content, Author::Agent, policy)?;
        super::parts::keep_option_ids(b.content.decision(), &mut content);
        b.content = content;
        if let Some(d) = depends_on {
            b.depends_on = d;
        }
        if heading.is_some() {
            b.heading = heading;
        }
        b.rewrite = false;
        self.touch(id, Author::Agent);
        self.text_changed = true;
        Ok(())
    }

    pub(super) fn insert(&mut self, after: Option<&str>, new: NewBlock, author: Author, policy: &Policy) -> Result<()> {
        if self.document.block(&new.id).is_some() {
            return Err(Error::refused("block_id", format!("block {} exists", new.id)));
        }
        let mut content = new.content;
        check_content(&content, policy)?;
        super::decisions::admit(None, &mut content, author, policy)?;
        let blocks = &self.document.blocks;
        let at = match after {
            Some(a) => {
                blocks
                    .iter()
                    .position(|b| b.id == a)
                    .ok_or_else(|| Error::not_found(Thing::Block, a))?
                    + 1
            }
            None => end_of(blocks, new.section),
        };
        self.added.push(new.id.clone());
        self.document.blocks.insert(
            at,
            Block {
                id: new.id,
                section: new.section,
                heading: new.heading,
                attrs: new.attrs,
                author,
                depends_on: new.depends_on,
                rewrite: false,
                seen: author == Author::Person,
                content,
            },
        );
        Ok(())
    }

    /// Nothing that points at the block may be left behind: neither a thread, open or closed,
    /// nor a `depends_on`.
    pub(super) fn remove(&mut self, id: &str, base: ContentVersion, by: Author) -> Result<()> {
        let decided = self
            .block_at(id, Some(base))?
            .content
            .decision()
            .is_some_and(|d| d.confirmed());
        if by != Author::Person && decided {
            return Err(Error::refused(
                "decision.person_decided",
                "the person decided this; only they remove it",
            ));
        }
        let d = &mut self.document;
        if let Some(t) = d.threads.iter().find(|t| t.block() == id) {
            return Err(Error::refused(
                "remove.thread",
                format!("block {id} has thread {}; its discussion would be lost", t.id),
            ));
        }
        let needs = |b: &&Block| b.id != id && b.depends_on.iter().any(|x| x == id);
        if let Some(b) = d.blocks.iter().find(needs) {
            return Err(Error::refused(
                "remove.depends_on",
                format!("block {} depends on {id}; revise its depends_on first", b.id),
            ));
        }
        d.blocks.retain(|b| b.id != id);
        self.removed.push(id.to_string());
        self.text_changed = true;
        Ok(())
    }

    pub(super) fn edit(&mut self, id: &str, base: Option<ContentVersion>, text: String) -> Result<()> {
        let b = self.block_at(id, base)?;
        match &mut b.content {
            Content::Text { text: t } => *t = text,
            Content::Decision(d) => {
                d.own = Some(text);
                d.confirm_by_person();
            }
        }
        b.rewrite = false;
        self.touch(id, Author::Person);
        self.mark_dependents(id);
        self.text_changed = true;
        Ok(())
    }

    pub(super) fn seen(&mut self, blocks: &[String]) {
        for b in &mut self.document.blocks {
            if blocks.is_empty() || blocks.contains(&b.id) {
                b.seen = true;
            }
        }
    }
}

/// After the last block whose section is not later than `section`.
fn end_of(blocks: &[Block], section: Option<Section>) -> usize {
    blocks.iter().rposition(|b| b.section <= section).map_or(0, |i| i + 1)
}

/// A decision has 2 to 6 options and its indexes point at them.
pub(super) fn check_content(c: &Content, policy: &Policy) -> Result<()> {
    let Content::Decision(d) = c else {
        return Ok(());
    };
    let n = d.options.len();
    let ids: Vec<_> = d.options.iter().filter_map(|o| o.id.as_ref()).collect();
    if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(Error::refused("decision.option_ids", "option ids are unique"));
    }
    if !(2..=6).contains(&n) {
        return Err(Error::refused("decision.options", "a decision has 2 to 6 options"));
    }
    let bad = |i: Option<usize>| i.is_some_and(|i| i >= n);
    if bad(d.chosen) || bad(d.recommended) {
        return Err(Error::refused("decision.index", "an option index is out of range"));
    }
    if policy.unique_labels && d.options.iter().map(|o| &o.label).collect::<BTreeSet<_>>().len() != n {
        return Err(Error::refused("decision.labels", "option labels are unique"));
    }
    Ok(())
}
