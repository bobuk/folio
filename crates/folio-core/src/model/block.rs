//! A block: a piece of text or a decision with its id, author and flags (SPEC §2).

use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Anchor, Author, ContentVersion, Decision, PartText, Resolution};

/// The sections of a CM Draft, in order. Standalone documents have none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Goal,
    What,
    Bounds,
    Check,
    /// «Finding out: …» of a large Request (CM decision 47).
    FindingOut,
}

/// Attributes folio does not read: extra classes and `key=value` pairs of the heading.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Attrs {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pairs: BTreeMap<String, String>,
}

impl Attrs {
    pub fn is_empty(&self) -> bool {
        self.classes.is_empty() && self.pairs.is_empty()
    }
}

/// What a block holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Content {
    Text { text: String },
    Decision(Decision),
}

impl Content {
    /// The words of the block as they read in the text; anchors count characters in it.
    pub fn text(&self) -> String {
        match self {
            Content::Text { text } => text.clone(),
            Content::Decision(d) => d.text(),
        }
    }

    /// The same words and state. Option ids are identity, not content, and do not count.
    pub fn same(&self, other: &Content) -> bool {
        match (self, other) {
            (Content::Decision(a), Content::Decision(b)) => a.plain() == b.plain(),
            _ => self == other,
        }
    }

    pub fn decision(&self) -> Option<&Decision> {
        match self {
            Content::Decision(d) => Some(d),
            Content::Text { .. } => None,
        }
    }
}

/// One block with its stable id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub id: String,
    #[serde(default)]
    pub section: Option<Section>,
    #[serde(default)]
    pub heading: Option<String>,
    #[serde(default, skip_serializing_if = "Attrs::is_empty")]
    pub attrs: Attrs,
    pub author: Author,
    /// Blocks this one depends on: a new choice there marks it `rewrite`.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// A decision it depends on changed; the agent must rewrite it.
    #[serde(default)]
    pub rewrite: bool,
    /// The person has seen its last change.
    #[serde(default)]
    pub seen: bool,
    pub content: Content,
}

impl Block {
    /// The words of the block (see `Content::text`).
    pub fn text(&self) -> String {
        self.content.text()
    }

    /// Where `anchor` is now: in the part it was made on and in no other, or, with no part,
    /// in the block's words.
    pub fn resolve(&self, anchor: &Anchor) -> Resolution {
        let Some(part) = &anchor.part else {
            return anchor.resolve(&self.text());
        };
        match self.content.decision().map(|d| d.part_text(part)) {
            Some(PartText::Text(text)) => anchor.resolve(text),
            Some(PartText::Repeated(count)) => Resolution::Ambiguous { count },
            Some(PartText::Gone) | None => Resolution::Orphaned,
        }
    }

    /// The text `anchor` counts its characters in; `None` when its part is gone.
    pub fn anchored_text(&self, anchor: &Anchor) -> Option<String> {
        let Some(part) = &anchor.part else {
            return Some(self.text());
        };
        match self.content.decision()?.part_text(part) {
            PartText::Text(text) => Some(text.to_string()),
            _ => None,
        }
    }

    /// The content version: SHA-256 over the heading, the meaningful attributes (class,
    /// section, `depends_on`, and for a decision `waits`, `by`, `product`) and the body.
    /// Author, `rewrite` and `seen` are state, not content.
    pub fn content_version(&self) -> ContentVersion {
        #[derive(Serialize)]
        struct Meaning<'a> {
            heading: &'a Option<String>,
            classes: &'a [String],
            section: Option<Section>,
            depends_on: &'a [String],
            content: &'a Content,
        }
        // An option's id is identity, not content: giving one to an option voids nothing.
        let plain = match &self.content {
            Content::Decision(d) => match d.plain() {
                Cow::Owned(d) => Some(Content::Decision(d)),
                Cow::Borrowed(_) => None,
            },
            Content::Text { .. } => None,
        };
        ContentVersion::of(&Meaning {
            heading: &self.heading,
            classes: &self.attrs.classes,
            section: self.section,
            depends_on: &self.depends_on,
            content: plain.as_ref().unwrap_or(&self.content),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_block(text: &str) -> Block {
        Block {
            id: "p1".into(),
            section: None,
            heading: Some("Plan".into()),
            attrs: Attrs::default(),
            author: Author::Agent,
            depends_on: vec![],
            rewrite: false,
            seen: false,
            content: Content::Text { text: text.into() },
        }
    }

    #[test]
    fn the_content_version_follows_meaning_not_state() {
        let a = text_block("Keep drafts.");
        let mut b = a.clone();
        b.seen = true;
        b.rewrite = true;
        b.author = Author::Person;
        b.attrs.pairs.insert("note".into(), "x".into());
        assert_eq!(a.content_version(), b.content_version());
        for change in [
            |b: &mut Block| b.heading = None,
            |b: &mut Block| b.attrs.classes.push("x".into()),
            |b: &mut Block| b.section = Some(Section::Goal),
            |b: &mut Block| b.depends_on.push("r1".into()),
            |b: &mut Block| b.content = Content::Text { text: "Other.".into() },
        ] {
            let mut c = a.clone();
            change(&mut c);
            assert_ne!(a.content_version(), c.content_version());
        }
    }
}
