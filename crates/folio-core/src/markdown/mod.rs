//! The file format (SPEC §3): a Markdown file with front matter, blocks that start at a
//! heading with `{#id}`, threads in `q>`/`a>`/`s>` lines and decisions as task lists.
//!
//! [`parse`] gives the [`Document`] and keeps byte spans of its own, keyed by block,
//! thread and message ids (the model holds none). [`Parsed::print`] writes a changed
//! document back by rewriting only the lines whose part changed: everything else stays
//! byte for byte, so `parsed.print(&parsed.doc)` is the source. [`Parsed::write`] also
//! checks that the result reads back as the document.
//!
//! [`parse_plain`] reads ordinary Markdown as a document too: its source is never written, and
//! what is said about it are [`Notes`] the host keeps apart.

mod anchor;
mod attrs;
mod canon;
mod checklist;
mod decision;
mod decision_edit;
mod discussion;
mod export;
mod front;
mod kinds;
mod lines;
pub(crate) mod list;
mod parse;
mod place;
mod plain;
mod print;
mod render;
mod sections;
mod selected;
mod threads;

use std::ops::Range;

pub use anchor::{locate, resolve, resolve_in};
pub use canon::canonical;
pub use export::{Include, clean_copy};
pub use front::scalar as yaml_scalar;
pub use plain::{Agreed, Checklist, ListOption, LostChoice, Notes, claims_folio, parse_plain};
pub use sections::Known;

use self::attrs::AttrList;
use self::decision_edit::DecisionSpan;
use self::front::Front;
use crate::model::{Document, MessageId, SuggestionId, ThreadId};

/// How bad a diagnostic is: errors stop writes and make `folio check` exit 7.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

/// A problem of the file, at a 1-based line.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Diagnostic {
    pub line: usize,
    pub severity: Severity,
    pub rule: &'static str,
    pub message: String,
}

/// A file read: the document, its problems and the spans to write it back.
#[derive(Clone, Debug)]
pub struct Parsed {
    src: String,
    pub doc: Document,
    pub diagnostics: Vec<Diagnostic>,
    /// The front matter says `folio: 1`.
    pub folio: bool,
    map: SpanMap,
    /// Set for ordinary Markdown ([`parse_plain`]).
    plain: Option<Box<plain::Plain>>,
}

/// Lines `range` with the break of the last one (`eol`): a part of the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Seg {
    pub start: usize,
    pub end: usize,
    /// The last line ends with a line break.
    pub eol: bool,
}

impl Seg {
    pub fn range(&self) -> Range<usize> {
        self.start..self.end
    }
}

#[derive(Clone, Debug)]
pub(crate) struct MsgSpan {
    pub id: MessageId,
    /// The id line's text (without its break) and attributes; `None` when the file has
    /// no id line for it yet.
    pub id_line: Option<(Range<usize>, AttrList)>,
    /// `q>` or `a>`.
    pub prefix: &'static str,
    pub lines: Seg,
}

#[derive(Clone, Debug)]
pub(crate) struct SugSpan {
    pub id: SuggestionId,
    pub id_line: (Range<usize>, AttrList),
    pub lines: Seg,
}

#[derive(Clone, Debug)]
pub(crate) struct ThreadSpan {
    pub id: ThreadId,
    pub messages: Vec<MsgSpan>,
    pub suggestions: Vec<SugSpan>,
    /// The end of its last line.
    pub last: Seg,
}

#[derive(Clone, Debug)]
pub(crate) struct BlockSpan {
    pub id: String,
    /// From the heading to the next block.
    pub range: Range<usize>,
    pub level: usize,
    /// The heading lines without the last break.
    pub heading: Range<usize>,
    pub brace: Range<usize>,
    pub attrs: AttrList,
    /// The heading lines through their break.
    pub head: Seg,
    /// Pieces of body text between threads, without blank lines around them.
    pub body: Vec<Seg>,
    pub decision: Option<DecisionSpan>,
    pub threads: Vec<ThreadSpan>,
    /// The end of the last line that is not blank: where new threads go.
    pub content_end: Seg,
}

/// The spans of a file.
#[derive(Clone, Debug, Default)]
pub(crate) struct SpanMap {
    pub eol: &'static str,
    /// After the BOM and the front matter.
    pub body_start: usize,
    pub front: Option<Front>,
    /// The preamble without blank lines around it.
    pub preamble: Option<Seg>,
    /// Where a block may go when it is the first: the end of the preamble.
    pub first_slot: Seg,
    pub blocks: Vec<BlockSpan>,
    /// Top-level headings with no id: (heading line, the block they are in).
    pub plain_headings: Vec<(Range<usize>, Option<String>)>,
}

/// Reads a file. Never fails: problems are diagnostics.
pub fn parse(src: &str) -> Parsed {
    parse::parse(src)
}

/// Why a document cannot be written to the file as it is.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the file cannot hold this as it is: {0}")]
pub struct Unwritable(pub String);

impl Parsed {
    /// The source this was read from.
    pub fn source(&self) -> &str {
        &self.src
    }

    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(|d| d.severity == Severity::Error)
    }

    /// Writes `new` back over the source: only lines whose part changed are rewritten.
    /// When anything changes, messages that had no id line get one.
    pub fn print(&self, new: &Document) -> String {
        print::print(self, new, false)
    }

    /// Like [`print`](Self::print), and every message gets its id line.
    pub fn print_with_ids(&self, new: &Document) -> String {
        print::print(self, new, true)
    }

    /// Prints `new` and checks that the file reads back as it (in the canonical form:
    /// what a file holds). Refused when it does not, e.g. a text line that would read as
    /// a heading with an id.
    pub fn write(&self, new: &Document) -> Result<String, Unwritable> {
        let out = self.print(new);
        let back = parse(&out);
        let (want, got) = (canonical(new), canonical(&back.doc));
        if want == got {
            return Ok(out);
        }
        Err(Unwritable(canon::first_difference(&want, &got)))
    }

    /// The top-level headings with no id, for `folio fmt`: the heading's line and the
    /// block it belongs to now.
    pub fn plain_headings(&self) -> &[(Range<usize>, Option<String>)] {
        &self.map.plain_headings
    }

    /// Where a new front matter key goes, or `None` with no front matter.
    pub fn front_end(&self) -> Option<usize> {
        self.map.front.as_ref().map(|f| f.close)
    }

    pub fn eol(&self) -> &'static str {
        self.map.eol
    }

    /// Where the body starts (after a BOM and the front matter).
    pub fn body_start(&self) -> usize {
        self.map.body_start
    }

    /// Threads by their spans: (thread, block, first line).
    pub fn thread_lines(&self) -> Vec<(ThreadId, String, usize)> {
        self.map
            .blocks
            .iter()
            .flat_map(|b| {
                b.threads.iter().map(|t| {
                    (
                        t.id.clone(),
                        b.id.clone(),
                        t.messages.first().map_or(t.last.start, |m| m.lines.start),
                    )
                })
            })
            .collect()
    }

    /// The 1-based line of byte `at`.
    pub fn line_of(&self, at: usize) -> usize {
        self.src[..at.min(self.src.len())].matches('\n').count() + 1
    }
}

/// A new file for `doc`.
pub fn render_new(doc: &Document) -> String {
    render::new_file(doc)
}
