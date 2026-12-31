//! Words that are finished come in one wave (SPEC §7.2), in the same time for a line and for a page.
//! And accepted words come where the old ones go. Only colours change in a wave: the whole text has
//! its place, and can be selected and copied, from the first frame.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use rune::{Color, El, InlineBox, Span};
use rune_kit::markdown::{Highlight, InlineDecorations, InlineTextCtx, Markdown};

use super::{Effect, Motions, OUT};
use crate::look::Look;
use crate::say::text;

/// The whole wave, and the part of it one word takes, in seconds.
pub(crate) const SECS: f64 = 0.5;
const WORD: f32 = 0.21;

/// Old words longer than this go at once: they would push the line about.
const SHORT: usize = 48;

/// How much of word `i` of `n` is there `past` seconds after the wave began.
fn ink(i: usize, n: usize, past: f32) -> f32 {
    let late = (SECS as f32 - WORD) * (i as f32 / n.max(1) as f32).min(1.0);
    OUT.eval(((past - late) / WORD).clamp(0.0, 1.0))
}

/// The words of `t`, by their bytes.
fn words(t: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    t.split_whitespace().map(move |w| {
        let at = w.as_ptr() as usize - t.as_ptr() as usize;
        at..at + w.len()
    })
}

/// How many words of the text stand before each of its paragraphs, by the paragraph's own words:
/// they are drawn in the order of the page.
#[derive(Default)]
pub(crate) struct Order {
    before: BTreeMap<u64, usize>,
    words: usize,
}

impl Order {
    fn before(&mut self, t: &str) -> usize {
        let mut h = DefaultHasher::new();
        t.hash(&mut h);
        let words = &mut self.words;
        *self.before.entry(h.finish()).or_insert_with(|| {
            let at = *words;
            *words += self::words(t).count();
            at
        })
    }
}

/// Words accepted in place of others, in one text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    pub old: String,
    pub new: String,
    /// The bytes of the new words in the text.
    pub at: Range<usize>,
}

/// What moves in the words of one text now.
#[derive(Clone)]
pub(crate) enum Coming {
    Wave {
        past: f32,
        of: usize,
        order: Rc<RefCell<Order>>,
        link: Color,
    },
    Accepted {
        part: f32,
        change: Rc<Change>,
        gone: Color,
    },
}

#[derive(Default)]
pub(crate) struct Waves {
    orders: RefCell<BTreeMap<String, Rc<RefCell<Order>>>>,
    accepted: RefCell<BTreeMap<String, Rc<Change>>>,
}

impl Motions {
    /// The words drawn at `key` are finished: they come in one wave.
    pub fn wave(&self, key: String) {
        self.waves.orders.borrow_mut().insert(key.clone(), Rc::default());
        self.start(Effect::Wave, key);
    }

    /// `change` was accepted in the words drawn at `key`.
    pub fn accepted(&self, key: String, change: Change) {
        self.stop_at(Effect::Wave, &key);
        self.waves.accepted.borrow_mut().insert(key.clone(), Rc::new(change));
        self.start(Effect::Accept, key);
    }

    /// What moves in the words `src`, drawn at `key`.
    pub fn coming(&self, key: &str, src: &str, look: Look) -> Option<Coming> {
        if let Some(part) = self.at(Effect::Accept, key) {
            let change = self.waves.accepted.borrow().get(key)?.clone();
            let gone = look.gone;
            return Some(Coming::Accepted { part, change, gone });
        }
        let past = self.at(Effect::Wave, key)? * SECS as f32;
        Some(Coming::Wave {
            past,
            of: words(src).count(),
            order: self.waves.orders.borrow().get(key)?.clone(),
            link: look.accent,
        })
    }
}

impl Coming {
    /// Another number for another frame.
    pub fn version(&self) -> u32 {
        match self {
            Coming::Wave { past, .. } => past.to_bits(),
            Coming::Accepted { part, .. } => part.to_bits() ^ 1,
        }
    }

    /// The light on the new words of a change.
    pub fn light(&self, look: Look) -> Option<(Vec<Range<usize>>, Highlight)> {
        match self {
            Coming::Accepted { part, change, .. } if !change.at.is_empty() => {
                let light = Highlight::new().bg(look.new.alpha(0.3 * (1.0 - part))).radius(3.0);
                Some((vec![change.at.clone()], light))
            }
            _ => None,
        }
    }

    pub fn on(self, md: Markdown) -> Markdown {
        let version = self.version();
        md.on_inline_text(move |ctx, t| self.paint(ctx, t))
            .on_inline_text_key(version)
    }

    fn paint(&self, ctx: &InlineTextCtx<'_>, t: &str) -> InlineDecorations {
        let none = InlineDecorations::new();
        match self {
            Coming::Wave { past, of, order, link } => {
                let before = order.borrow_mut().before(t);
                let linked = |at: usize| ctx.links().iter().any(|(a, b, _)| (*a..*b).contains(&at));
                none.with_spans(words(t).enumerate().filter_map(|(i, w)| {
                    let ink = ink(before + i, *of, *past);
                    let there = linked(w.start);
                    let color = if there { *link } else { ctx.color() };
                    (ink < 1.0).then(|| Span {
                        color: Some(color.alpha(color.a * ink)),
                        // As the kit draws the line under a link, and it comes with its words.
                        underline: there.then(|| color.alpha(color.a * 0.4 * ink)),
                        ..Span::new(w.start, w.end)
                    })
                }))
            }
            Coming::Accepted { part, change, gone } => {
                let (old, new) = (change.old.trim(), change.new.trim());
                let mut places = t.match_indices(new);
                let (Some((at, _)), None) = (places.next().filter(|_| !new.is_empty()), places.next()) else {
                    return none;
                };
                let color = ctx.color();
                let out = none.with_span(Span::new(at, at + new.len()).color(color.alpha(color.a * part)));
                let letters = old.chars().count();
                if letters == 0 || letters > SHORT || old.contains('\n') {
                    return out;
                }
                let font = ctx.font();
                let (wide, high) = (letters as f32 * font.size * 0.55, font.size);
                let slot = InlineBox::new(wide * (1.0 - part), high);
                out.with_box_at(at, slot, going(old, *gone, *part, font))
            }
        }
    }
}

/// The old words, as they go.
fn going(old: &str, color: Color, part: f32, font: rune::TextStyle) -> El {
    let words = text(old).font(font).color(color).strikes([(0, old.len(), None)]);
    rune::row()
        .key("accept-old")
        .w_full()
        .h_full()
        .items_center()
        .clip_x()
        .opacity(1.0 - part)
        .a11y_hidden()
        .child(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_takes_as_long_for_three_words_as_for_three_thousand() {
        for n in [1, 3, 3000] {
            assert_eq!(ink(0, n, 0.0), 0.0);
            assert_eq!(ink(n - 1, n, SECS as f32), 1.0, "{n} words");
            let half: Vec<f32> = (0..n).map(|i| ink(i, n, 0.25)).collect();
            assert!(half.is_sorted_by(|a, b| a + 1e-3 >= *b), "the first words are ahead");
        }
        assert!(ink(2999, 3000, 0.28) < 0.01, "the last word waits for its turn");
    }

    #[test]
    fn a_paragraph_drawn_again_keeps_its_turn() {
        let mut o = Order::default();
        assert_eq!((o.before("one two"), o.before("three")), (0, 2));
        assert_eq!((o.before("one two"), o.before("four")), (0, 3));
        let t = " a  bé c";
        assert_eq!(words(t).map(|r| &t[r]).collect::<Vec<_>>(), ["a", "bé", "c"]);
    }
}
