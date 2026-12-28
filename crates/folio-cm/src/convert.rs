//! CM's Draft JSON ↔ folio-core's Document, losslessly for every field CM has.
//!
//! - The Draft's `version` is the document's `revision`; block versions (CM's base of
//!   a revise) stay in `CmDraft::block_versions`.
//! - The Analyst is the agent. `decided_by = person` is a confirmation on the current
//!   question (CM never voided one).
//! - A comment is a thread `t` + its number in base32; messages get ids by place, and an
//!   answer replies to the latest question before it. A person's message is a question: CM's
//!   comments have no instructions.
//! - CM's comments are on the words of a block. A thread on one part of a decision has no
//!   place there: the conversion refuses it, since a comment without its part would read as
//!   one on the answer. An option's id with no thread on it says nothing and is left out.
//! - Accepted is Done; `auto` and the old `undo_until` stay in `CmDraft::lifecycle`, and what
//!   the person changed after Accept in `CmDraft::done_history`.

use std::collections::BTreeMap;

use folio_core::{
    Anchor, Attrs, Author, Block, Content, Decision, DecisionOption, DocState, Document, Message, MessageId,
    MessageKind, Meta, Section, Thread, ThreadId, ThreadState, Tldr, WaitReason,
};

use crate::wire;
use crate::{CmDraft, Lifecycle};

/// Why a document has no CM form.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConvertError {
    #[error("comment id {0} does not fit a thread id")]
    CommentId(u32),
    #[error("{0} has no place in a CM Draft")]
    NotCm(String),
}

pub fn author(a: wire::DraftAuthor) -> Author {
    match a {
        wire::DraftAuthor::Person => Author::Person,
        wire::DraftAuthor::Analyst => Author::Agent,
        wire::DraftAuthor::Daemon => Author::Daemon,
    }
}

pub fn author_back(a: Author) -> wire::DraftAuthor {
    match a {
        Author::Person => wire::DraftAuthor::Person,
        Author::Agent => wire::DraftAuthor::Analyst,
        Author::Daemon => wire::DraftAuthor::Daemon,
    }
}

pub fn section(s: wire::Section) -> Section {
    match s {
        wire::Section::Goal => Section::Goal,
        wire::Section::WhatWeDo => Section::What,
        wire::Section::Bounds => Section::Bounds,
        wire::Section::HowToCheck => Section::Check,
        wire::Section::FindingOut => Section::FindingOut,
    }
}

fn section_back(s: Option<Section>, block: &str) -> Result<wire::Section, ConvertError> {
    Ok(
        match s.ok_or_else(|| ConvertError::NotCm(format!("block {block} with no section")))? {
            Section::Goal => wire::Section::Goal,
            Section::What => wire::Section::WhatWeDo,
            Section::Bounds => wire::Section::Bounds,
            Section::Check => wire::Section::HowToCheck,
            Section::FindingOut => wire::Section::FindingOut,
        },
    )
}

fn waits(w: wire::WaitReason) -> WaitReason {
    match w {
        wire::WaitReason::Irreversible => WaitReason::Irreversible,
        wire::WaitReason::Scope => WaitReason::Scope,
        wire::WaitReason::NoRecommendation => WaitReason::NoRecommendation,
    }
}

fn waits_back(w: WaitReason) -> wire::WaitReason {
    match w {
        WaitReason::Irreversible => wire::WaitReason::Irreversible,
        WaitReason::Scope => wire::WaitReason::Scope,
        WaitReason::NoRecommendation => wire::WaitReason::NoRecommendation,
    }
}

pub fn content(c: &wire::BlockContent) -> Content {
    match c {
        wire::BlockContent::Text { text } => Content::Text { text: text.clone() },
        wire::BlockContent::Decision(d) => {
            let mut out = Decision {
                question: d.question.clone(),
                options: d
                    .options
                    .iter()
                    .map(|o| DecisionOption {
                        id: None,
                        label: o.label.clone(),
                        text: o.text.clone(),
                    })
                    .collect(),
                chosen: d.chosen,
                own: d.own.clone(),
                recommended: d.recommended,
                reason: d.reason.clone(),
                decided_by: author(d.decided_by),
                confirmed_at: None,
                waits: d.waits.map(waits),
                product: d.product,
            };
            if out.decided_by == Author::Person {
                out.confirmed_at = Some(out.question_version());
            }
            Content::Decision(out)
        }
    }
}

pub fn content_back(c: &Content) -> wire::BlockContent {
    match c {
        Content::Text { text } => wire::BlockContent::Text { text: text.clone() },
        Content::Decision(d) => wire::BlockContent::Decision(wire::Decision {
            question: d.question.clone(),
            options: d
                .options
                .iter()
                .map(|o| wire::DraftOption {
                    label: o.label.clone(),
                    text: o.text.clone(),
                })
                .collect(),
            chosen: d.chosen,
            own: d.own.clone(),
            recommended: d.recommended,
            reason: d.reason.clone(),
            decided_by: author_back(d.decided_by),
            waits: d.waits.map(waits_back),
            product: d.product,
        }),
    }
}

pub fn tldr(t: &wire::Tldr) -> Tldr {
    Tldr {
        decided: t.decided.clone(),
        from_you: t.from_you.clone(),
        risk: t.risk.clone(),
    }
}

pub fn tldr_back(t: &Tldr) -> wire::Tldr {
    wire::Tldr {
        decided: t.decided.clone(),
        from_you: t.from_you.clone(),
        risk: t.risk.clone(),
    }
}

pub fn thread_id(comment: u32) -> Result<ThreadId, ConvertError> {
    ThreadId::from_number(comment).ok_or(ConvertError::CommentId(comment))
}

fn thread(c: &wire::Comment) -> Result<Thread, ConvertError> {
    let id = thread_id(c.id)?;
    let mut messages: Vec<Message> = Vec::new();
    for (i, m) in c.thread.iter().enumerate() {
        let a = author(m.author);
        let in_reply_to = match a {
            Author::Person => None,
            _ => messages
                .iter()
                .rev()
                .find(|m| m.author == Author::Person)
                .map(|m| m.id.clone()),
        };
        messages.push(Message {
            id: MessageId::new(id.clone(), i as u32 + 1),
            author: a,
            text: m.text.clone(),
            in_reply_to,
            // CM's comments know only questions: its JSON has no kind to read.
            kind: (a == Author::Person).then_some(MessageKind::Question),
            activations: Vec::new(),
            selected: None,
        });
    }
    Ok(Thread {
        anchor: Anchor {
            block: c.anchor.block.clone(),
            quote: c.anchor.quote.clone(),
            prefix: String::new(),
            suffix: String::new(),
            start: c.anchor.start,
            end: c.anchor.end,
            part: None,
        },
        id,
        state: ThreadState::Open,
        messages,
        suggestions: Vec::new(),
    })
}

fn comment(t: &Thread) -> Result<wire::Comment, ConvertError> {
    if t.closed() || !t.suggestions.is_empty() {
        return Err(ConvertError::NotCm(format!(
            "thread {} closed or with suggestions",
            t.id
        )));
    }
    if let Some(part) = &t.anchor.part {
        return Err(ConvertError::NotCm(format!(
            "thread {} on the {} of a decision",
            t.id, part.kind
        )));
    }
    if let Some(m) = t.messages.iter().find(|m| m.activation().is_some()) {
        return Err(ConvertError::NotCm(format!("instruction {}", m.id)));
    }
    Ok(wire::Comment {
        id: t.id.number(),
        anchor: wire::Anchor {
            block: t.anchor.block.clone(),
            start: t.anchor.start,
            end: t.anchor.end,
            quote: t.anchor.quote.clone(),
        },
        thread: t
            .messages
            .iter()
            .map(|m| wire::Message {
                author: author_back(m.author),
                text: m.text.clone(),
            })
            .collect(),
    })
}

impl<P> CmDraft<P> {
    /// CM's stored Draft as a folio document with CM's own parts beside it.
    pub fn from_wire(d: wire::Draft<P>) -> Result<CmDraft<P>, ConvertError> {
        let (state, done_at, lifecycle) = match d.state {
            wire::DraftState::Open => (DocState::Open, None, Lifecycle::default()),
            wire::DraftState::Accepted { at, auto, undo_until } => {
                (DocState::Done, Some(at), Lifecycle { auto, undo_until })
            }
        };
        let block_versions: BTreeMap<String, u32> = d.blocks.iter().map(|b| (b.id.clone(), b.version)).collect();
        let blocks = d
            .blocks
            .iter()
            .map(|b| Block {
                id: b.id.clone(),
                section: Some(section(b.section)),
                heading: None,
                attrs: Attrs::default(),
                author: author(b.author),
                depends_on: b.depends_on.clone(),
                rewrite: b.rewrite,
                seen: b.seen,
                content: content(&b.content),
            })
            .collect();
        let threads = d.comments.iter().map(thread).collect::<Result<_, _>>()?;
        Ok(CmDraft {
            request: d.request,
            document: Document {
                meta: Meta {
                    title: None,
                    state,
                    done_at,
                    extra: BTreeMap::new(),
                },
                revision: d.version,
                tldr: tldr(&d.tldr),
                preamble: String::new(),
                blocks,
                threads,
            },
            plan: d.plan,
            lifecycle,
            block_versions,
            done_history: d.done_history,
        })
    }
}

impl<P: Clone> CmDraft<P> {
    /// The Draft as CM stores it. Refused for what CM cannot hold: a block with no
    /// section, a heading or attributes, a closed thread, a suggestion, a thread on a part
    /// of a decision, an instruction, a title.
    pub fn to_wire(&self) -> Result<wire::Draft<P>, ConvertError> {
        let doc = &self.document;
        if doc.meta.title.is_some() || !doc.meta.extra.is_empty() || !doc.preamble.is_empty() {
            return Err(ConvertError::NotCm("a title, front matter or preamble".into()));
        }
        let state = match (doc.meta.state, doc.meta.done_at) {
            (DocState::Open, _) => wire::DraftState::Open,
            (DocState::Done, at) => wire::DraftState::Accepted {
                at: at.unwrap_or(0),
                auto: self.lifecycle.auto,
                undo_until: self.lifecycle.undo_until,
            },
        };
        let blocks = doc
            .blocks
            .iter()
            .map(|b| {
                if b.heading.is_some() || !b.attrs.is_empty() {
                    return Err(ConvertError::NotCm(format!(
                        "block {} with a heading or attributes",
                        b.id
                    )));
                }
                Ok(wire::Block {
                    id: b.id.clone(),
                    section: section_back(b.section, &b.id)?,
                    version: self.block_version(&b.id),
                    author: author_back(b.author),
                    depends_on: b.depends_on.clone(),
                    rewrite: b.rewrite,
                    seen: b.seen,
                    content: content_back(&b.content),
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(wire::Draft {
            request: self.request,
            version: doc.revision,
            tldr: tldr_back(&doc.tldr),
            blocks,
            comments: doc.threads.iter().map(comment).collect::<Result<_, _>>()?,
            state,
            plan: self.plan.clone(),
            done_history: self.done_history.clone(),
        })
    }
}
