//! Every word the window draws goes through here (SPEC §7): what a person reads can be selected and
//! copied, and is selectable unless it says why not. `tests/readable.rs` holds the page to it.

use rune::{El, text as drawn};
use rune_kit::Markdown;

/// Words to read: they can be selected.
pub(crate) fn text(words: impl Into<String>) -> El {
    drawn(words.into()).selectable(true)
}

/// Markdown to read: its words can be selected, which the kit's own are not by default.
pub(crate) fn markdown(src: impl Into<String>) -> Markdown {
    Markdown::new(src.into()).selectable(true)
}

/// Words that are no text to read: the name of a control or of a row of a list that a press
/// opens, or a mark beside the text.
pub(crate) fn label(words: impl Into<String>) -> El {
    drawn(words.into())
}
