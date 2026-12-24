//! `folio ask --part`: the words of one part of a decision as the file has them now.

use folio_core::markdown::locate;
use folio_core::{CharRange, Document, PartKind, PartRange, Resolution};

use super::ops::{char_range, usage};
use crate::host::option_index;
use crate::host::{HostError, Result};

/// How the words are given: `--quote` or `--range`.
pub struct Words<'a> {
    pub quote: Option<&'a str>,
    pub range: Option<&'a str>,
}

/// The words of `part` (of `option` for a label or a text) the question is about.
pub fn words(doc: &Document, block: &str, part: &str, option: Option<&str>, words: Words) -> Result<PartRange> {
    let kind: PartKind = part.parse().map_err(|_| {
        let names = PartKind::ALL.map(PartKind::name).join(", ");
        usage(format!("--part is one of {names}, not {part}"))
    })?;
    let d = doc
        .block(block)
        .ok_or_else(|| HostError::NotFound(format!("block {block} does not exist")))?
        .content
        .decision()
        .ok_or_else(|| HostError::Refused(format!("block {block} is text, not a decision")))?;
    let whole = CharRange { start: 0, end: 0 };
    let found = match (option, kind.of_option()) {
        (Some(o), true) => PartRange::of_option(d, kind, option_index(doc, block, o)?, whole),
        (None, true) => return Err(usage(format!("--part {kind} needs --option"))),
        (Some(_), false) => return Err(usage(format!("--part {kind} takes no --option"))),
        (None, false) => PartRange::new(d, kind, whole),
    };
    let mut found = found.ok_or_else(|| HostError::NotFound(format!("block {block} has no {kind}")))?;
    let quote = match (words.quote, words.range) {
        (_, Some(r)) => {
            found.range = char_range(r)?;
            return Ok(found);
        }
        (Some(q), None) => q,
        (None, None) => return Err(usage("--part needs --quote or --range")),
    };
    found.range = match locate(&found.seen, quote) {
        Resolution::Resolved { start, end } => CharRange { start, end },
        Resolution::Ambiguous { count } => {
            return Err(HostError::Refused(format!(
                "«{quote}» is in the {kind} of block {block} {count} times; give --range"
            )));
        }
        _ => {
            return Err(HostError::NotFound(format!(
                "«{quote}» is not in the {kind} of block {block}"
            )));
        }
    };
    Ok(found)
}
