//! The words the person selected for a message, on its id line: `selected="…"`, the blocks they
//! are in as `blocks="goal p1"`, the message they are in as `of=t0001.2`.

use super::attrs::AttrList;
use crate::model::{Author, Message, Selected};

pub fn read(a: &AttrList) -> Option<Selected> {
    let text = a.pair("selected").filter(|t| !t.trim().is_empty())?;
    Some(Selected {
        text: text.to_string(),
        blocks: a
            .pair("blocks")
            .map(|b| b.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default(),
        of: a.pair("of").and_then(|m| m.parse().ok()),
    })
}

/// Only what `m` has is changed: attributes folio does not read stay as they are written.
pub fn write(a: &mut AttrList, m: &Message) {
    let now = m.selected.as_ref().filter(|_| m.author == Author::Person);
    if read(a).as_ref() == now {
        return;
    }
    let blocks = now.map(|s| s.blocks.join(" ")).filter(|b| !b.is_empty());
    let of = now.and_then(|s| s.of.as_ref()).map(ToString::to_string);
    a.set_pair("selected", now.map(|s| s.text.as_str()));
    a.set_pair("blocks", blocks.as_deref());
    a.set_pair("of", of.as_deref());
}
