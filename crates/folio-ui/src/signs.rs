//! What stands on the words of a text besides the matches of a search: quotes of open threads, the
//! words a question is being written on, words the agent changed. On drawn words they are painted;
//! a diagram or an image has no words, so its frame carries them ([`crate::media`]). Each has a key
//! the cards of the threads and the ways to a change find it by.

use std::ops::Range;

use folio_core::ThreadId;
use rune::Color;
use rune_kit::markdown::Highlight;

use crate::beside;
use crate::look::Look;
use crate::search::Marks;
use crate::win::Window;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    /// The quote of an open thread.
    Quote(ThreadId),
    /// The words of the question being written, or chosen for a thread.
    Written,
    /// Changed words, by the key of their mark, which nobody sees.
    Changed(String),
}

/// Signs by the bytes of the source, in the order they are painted in.
pub(crate) type Signs = Vec<(Range<usize>, Sign)>;

impl Sign {
    pub fn color(&self, s: &Window, look: Look) -> Color {
        match self {
            Sign::Quote(t) if s.beside.lit(t) => look.accent.alpha(0.3),
            Sign::Quote(_) => look.accent.alpha(0.12),
            Sign::Written => look.accent.alpha(0.3),
            Sign::Changed(_) => Color::TRANSPARENT,
        }
    }

    pub fn key(&self, s: &Window) -> Option<String> {
        match self {
            Sign::Quote(t) => s.beside.on.then(|| beside::quote_key(t)),
            Sign::Written => None,
            Sign::Changed(key) => Some(key.clone()),
        }
    }

    fn mark(&self, s: &Window, look: Look) -> Highlight {
        let mark = Highlight::new().bg(self.color(s, look));
        let mark = match self {
            Sign::Changed(_) => mark,
            _ => mark.radius(3.0),
        };
        match self.key(s) {
            Some(key) => mark.key(key),
            None => mark,
        }
    }
}

/// How `signs` are painted on drawn words.
pub(crate) fn paint(s: &Window, signs: &Signs, look: Look) -> Marks {
    let one = |(r, sign): &(Range<usize>, Sign)| (vec![r.clone()], sign.mark(s, look));
    signs.iter().map(one).collect()
}
