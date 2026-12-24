//! Where the words of a thread are now (SPEC §2, «Lookup»): the one answer that the window, the
//! diagnostics of a file, a suggestion and `Accept` all use.
//!
//! The order is fixed, and the first step that is certain ends it:
//!
//! 1. A thread on a whole block stays at its block.
//! 2. In the block (or the part of a decision) of the anchor: the exact words with the whole
//!    context on both sides, when that is one place.
//! 3. There too: every place with the same words (also with other whitespace or markup) and
//!    every place whose words read almost the same, scored by words and context.
//! 4. Only when 3 finds nothing: the text of the other blocks, by stricter rules.
//!
//! A place counts only with enough agreement, and only with a clear lead over every other
//! one. Two places too close to tell are `ambiguous`; none good enough is `orphaned`. The
//! offsets of an anchor never choose between places. An anchor on a part of a decision is
//! looked for in that part alone, and no thread moves into a decision by itself.
//!
//! All numbers are percents of letters, in whole numbers: the same input gives the same answer
//! on every machine.

mod align;
mod score;
mod settle;
mod shown;

use serde::{Deserialize, Serialize};

use self::score::{Candidate, Finder};
pub use self::shown::plain;
#[cfg(feature = "markdown")]
pub(crate) use self::shown::shown;
use crate::model::{Anchor, Block, Content, Document, Part, PartText, Resolution};
use crate::ops::CharRange;

/// The same words need this much of their context beside them in their block, when they are few
/// ([`LONG_WORDS`], [`LONG_LETTERS`]); or less than this much of it is left in the whole text,
/// which was written anew then. Between the two the quote is gone and its look-alike stayed.
pub const SAME_CONTEXT: usize = 25;
/// A quote this long, in words and in letters, is found in its block also when all around it
/// changed.
pub const LONG_WORDS: usize = 3;
pub const LONG_LETTERS: usize = 12;
/// Shorter ones, and long ones up to this many letters, are not found where the words that stood
/// beside them stand better somewhere else: that place had the same words before.
pub const SURE_LETTERS: usize = 30;
/// Changed words must agree this much with the quote, with the ends of paragraphs and without them.
pub const EDITED_WORDS: usize = 60;
/// And their context this much on both sides, the edge of a text too.
pub const EDITED_CONTEXT: usize = 75;
/// The best place leads every other one by this much: words plus context, of 200. Between places
/// with the same words some word beside the quote must agree: a sign or the edge of a text tells
/// no place from another.
pub const LEAD: usize = 20;
/// In another block the context agrees at least this much, on every side that has words.
pub const MOVED_CONTEXT: usize = 50;
/// And the quote with the context that agrees has at least this many letters.
pub const MOVED_LETTERS: usize = 20;
/// Changed words in another block agree this much, their context as [`EDITED_CONTEXT`] says.
pub const MOVED_EDITED: usize = 70;
/// And at least this many letters of the context agree.
pub const MOVED_EDITED_LETTERS: usize = 16;

/// The place of a thread's words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub block: String,
    /// The part of a decision whose text `start` and `end` count in; `None`: the block's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    /// Characters of that text, in its source.
    pub start: usize,
    pub end: usize,
    /// The anchor says it as it is: the same block, the exact words, the whole context.
    pub exact: bool,
}

impl Target {
    pub fn range(&self) -> CharRange {
        CharRange {
            start: self.start,
            end: self.end,
        }
    }
}

/// Where a thread is in a document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Found {
    /// The thread is about this whole block.
    WholeBlock {
        block: String,
    },
    At(Target),
    /// The words fit this many places, and nothing tells which.
    Ambiguous {
        count: usize,
    },
    /// The words are nowhere with enough agreement, or their block or part is gone.
    Orphaned,
}

impl Found {
    pub fn target(&self) -> Option<&Target> {
        match self {
            Found::At(t) => Some(t),
            _ => None,
        }
    }

    /// The block the thread is at now; `None` when that is uncertain.
    pub fn block(&self) -> Option<&str> {
        match self {
            Found::WholeBlock { block } => Some(block),
            Found::At(t) => Some(&t.block),
            _ => None,
        }
    }

    /// The person must say where the thread belongs.
    pub fn uncertain(&self) -> bool {
        matches!(self, Found::Ambiguous { .. } | Found::Orphaned)
    }

    /// The same answer without the block, as [`Block::resolve`] gives it.
    pub fn resolution(&self) -> Resolution {
        match self {
            Found::WholeBlock { .. } => Resolution::WholeBlock,
            Found::At(t) => Resolution::Resolved {
                start: t.start,
                end: t.end,
            },
            Found::Ambiguous { count } => Resolution::Ambiguous { count: *count },
            Found::Orphaned => Resolution::Orphaned,
        }
    }
}

impl Document {
    /// Where the words of `anchor` are now, in this document.
    pub fn find(&self, anchor: &Anchor) -> Found {
        let own = self.block(&anchor.block);
        if anchor.is_whole_block() {
            return match own {
                Some(b) => Found::WholeBlock { block: b.id.clone() },
                None => Found::Orphaned,
            };
        }
        let here = own.map(|b| in_block(b, anchor));
        let rivals = match here {
            Some(In::At(c)) => return at(anchor, &anchor.block, &c),
            Some(In::Ambiguous(count)) => return Found::Ambiguous { count },
            Some(In::Nowhere(rivals)) => rivals,
            None => Vec::new(),
        };
        // A part is never another part, and an answer is never a text somewhere else.
        if anchor.part.is_some() || own.is_some_and(|b| b.content.decision().is_some()) {
            return Found::Orphaned;
        }
        self.elsewhere(anchor, rivals)
    }

    /// Step 4: the other blocks. The parts of decisions are only rivals: a thread does not go
    /// into one by itself.
    fn elsewhere(&self, anchor: &Anchor, rivals: Vec<Candidate>) -> Found {
        let finder = Finder::new(anchor);
        if !finder.may_move() {
            return Found::Orphaned;
        }
        let own = self.block(&anchor.block).map(Block::text);
        let mut all: Vec<(Option<&str>, Candidate)> = rivals.into_iter().map(|c| (None, c)).collect();
        for b in self.blocks.iter().filter(|b| b.id != anchor.block) {
            match &b.content {
                Content::Text { text } => {
                    all.extend(
                        finder
                            .moved(text, own.as_deref())
                            .into_iter()
                            .map(|c| (Some(b.id.as_str()), c)),
                    );
                }
                Content::Decision(d) => {
                    let options = d.options.iter().flat_map(|o| [o.label.as_str(), o.text.as_str()]);
                    let texts = [d.question.as_str(), d.reason.as_str()]
                        .into_iter()
                        .chain(d.own.as_deref())
                        .chain(options);
                    all.extend(texts.flat_map(|t| finder.moved(t, None)).map(|c| (None, c)));
                }
            }
        }
        let good = |(_, c): &&(Option<&str>, Candidate)| c.moved_enough();
        let Some((_, best)) = all.iter().filter(good).max_by_key(|(_, c)| c.rank()) else {
            return Found::Orphaned;
        };
        let near: Vec<_> = all.iter().filter(|(_, c)| !best.leads(c)).collect();
        match near.as_slice() {
            [(Some(block), c)] => at(anchor, block, c),
            [(None, _)] => Found::Orphaned,
            many => Found::Ambiguous { count: many.len() },
        }
    }
}

fn at(anchor: &Anchor, block: &str, c: &Candidate) -> Found {
    Found::At(Target {
        block: block.to_string(),
        part: anchor.part.clone(),
        start: c.start,
        end: c.end,
        exact: c.exact,
    })
}

/// What one text says.
pub(crate) enum In {
    At(Candidate),
    Ambiguous(usize),
    /// Nothing good enough; the places that were too weak still are rivals of a place elsewhere.
    Nowhere(Vec<Candidate>),
}

impl In {
    fn resolution(self) -> Resolution {
        match self {
            In::At(c) => Resolution::Resolved {
                start: c.start,
                end: c.end,
            },
            In::Ambiguous(count) => Resolution::Ambiguous { count },
            In::Nowhere(_) => Resolution::Orphaned,
        }
    }
}

/// Steps 2 and 3 in the text the anchor counts in. `edited`: changed words count too.
pub(crate) fn in_text(anchor: &Anchor, text: &str, edited: bool) -> Resolution {
    if anchor.is_whole_block() {
        return Resolution::WholeBlock;
    }
    look(anchor, text, edited).resolution()
}

/// Where `anchor` is in `b` alone.
pub(crate) fn within(b: &Block, anchor: &Anchor) -> Resolution {
    if anchor.is_whole_block() {
        return Resolution::WholeBlock;
    }
    in_block(b, anchor).resolution()
}

fn in_block(b: &Block, anchor: &Anchor) -> In {
    match (&b.content, &anchor.part) {
        (Content::Text { text }, None) => look(anchor, text, true),
        // An anchor older than the parts is on the words of the answer. Another option may read
        // almost the same, so only the same words are the ones the person meant.
        (Content::Decision(d), None) => look(anchor, &d.text(), false),
        (Content::Text { .. }, Some(_)) => In::Nowhere(Vec::new()),
        (Content::Decision(d), Some(part)) => match d.part_text(part) {
            PartText::Text(text) => look(anchor, text, true),
            PartText::Repeated(count) => In::Ambiguous(count),
            PartText::Gone => In::Nowhere(Vec::new()),
        },
    }
}

fn look(anchor: &Anchor, text: &str, edited: bool) -> In {
    let exact = anchor.whole_places(text);
    if let [start] = exact.as_slice() {
        return In::At(Candidate::exact(*start, start + anchor.quote.chars().count()));
    }
    let all = Finder::new(anchor).here(text, edited);
    let Some(best) = all.iter().max_by_key(|c| c.rank()) else {
        return In::Nowhere(all);
    };
    let near: Vec<&Candidate> = all.iter().filter(|c| !best.leads(c)).collect();
    let close = near.iter().filter(|c| c.same || c.enough()).count();
    match near.as_slice() {
        [one] if one.enough() => In::At((*one).clone()),
        _ if close > 1 => In::Ambiguous(close),
        _ => In::Nowhere(all),
    }
}
