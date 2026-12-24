//! Where on the page a person sees that a block changed: its changed words, which carry marks
//! nobody sees, and the rows of its options. The window finds these elements to know that a change
//! is on the screen, and to lead to it.

use std::ops::Range;

use folio_core::{BlockChange, Body, Choice, Document, PartKind, Passage, Question, pair_options};
use rune::{Color, ElementInfo};
use rune_kit::markdown::Highlight;

use super::compare;
use crate::picked::Drawn;
use crate::search::Marks;
use crate::win::Window;

/// The key of a mark on changed words: `changed-<n>-<block>`.
const CHANGED: &str = "changed-";

/// Words drawn as Markdown: a text block's, or a part of a decision.
type Field = Option<(PartKind, Option<usize>)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Places {
    words: Vec<(Field, Vec<Range<usize>>)>,
    /// The keys of whole elements.
    keys: Vec<String>,
}

/// The block a mark on changed words is in.
pub(crate) fn of_mark(key: &str) -> Option<&str> {
    let (n, block) = key.strip_prefix(CHANGED)?.split_once('-')?;
    n.bytes().all(|b| b.is_ascii_digit()).then_some(block)
}

impl Places {
    /// `parts`: the page draws the parts of a decision as Markdown.
    pub fn of(c: &BlockChange, d: &Document, parts: bool) -> Places {
        let mut out = Places::default();
        let (Some(was), Some(now), Some(_)) = (&c.before, &c.now, d.block(&c.block)) else {
            return out;
        };
        if c.kind != folio_core::ChangeKind::Changed {
            return out;
        }
        let title = |p: &Passage| p.heading.clone().unwrap_or_default();
        if title(was) != title(now) {
            out.keys.push(format!("heading-{}", c.block));
        }
        match (&was.body, &now.body) {
            (Body::Text(a), Body::Text(b)) => out.words.push((None, compare::places(a, b))),
            (Body::Decision(a), Body::Decision(b)) => out.decision(&c.block, a, b, parts),
            _ => {}
        }
        out
    }

    fn decision(&mut self, id: &str, was: &Question, now: &Question, parts: bool) {
        let whole = format!("decision-{id}");
        let row = |i: usize| format!("opt-{id}-{i}");
        let mut words = |field: (PartKind, Option<usize>), a: &str, b: &str, el: String| {
            if a != b && parts {
                self.words.push((Some(field), compare::places(a, b)));
            } else if a != b {
                self.keys.push(el);
            }
        };
        words((PartKind::Question, None), &was.question, &now.question, whole.clone());
        words((PartKind::Reason, None), &was.reason, &now.reason, whole.clone());
        let pairs = pair_options(&was.options, &now.options);
        for (i, j) in &pairs {
            if let (Some(i), Some(j)) = (*i, *j) {
                let (a, b) = (&was.options[i], &now.options[j]);
                words((PartKind::OptionLabel, Some(j)), &a.label, &b.label, row(j));
                words((PartKind::OptionText, Some(j)), &a.text, &b.text, row(j));
            }
        }
        if let (Some(Choice::Own(a)), Some(Choice::Own(b))) = (&was.choice, &now.choice) {
            words((PartKind::Own, None), a, b, format!("own-{id}"));
        }
        // The row an option came in, and the one beside the place of an option that went.
        for (n, pair) in pairs.iter().enumerate() {
            let beside = || {
                let before = pairs[..n].iter().rev().find_map(|p| p.1);
                before.or_else(|| pairs[n..].iter().find_map(|p| p.1))
            };
            match pair {
                (None, Some(j)) => self.keys.push(row(*j)),
                (Some(_), None) => self.keys.push(beside().map_or(whole.clone(), row)),
                _ => {}
            }
        }
        for (a, b) in [(&was.recommended, &now.recommended), (&was.choice, &now.choice)] {
            if was.same_choice(a, now, b) {
                continue;
            }
            let at = |c: &Option<Choice>| match c {
                Some(Choice::Option(l)) => now.options.iter().position(|o| &o.label == l).map(row),
                Some(Choice::Own(_)) => Some(format!("own-{id}")),
                None => None,
            };
            let own = matches!((a, b), (Some(Choice::Own(_)), Some(Choice::Own(_))));
            if !own {
                self.keys.push(at(b).or_else(|| at(a)).unwrap_or(whole.clone()));
            }
        }
    }

    /// The elements of the page that show it.
    pub fn found<'a>(&self, block: &str, elements: &'a [ElementInfo]) -> Vec<&'a ElementInfo> {
        let mine = |k: &str| of_mark(k) == Some(block) || self.keys.iter().any(|m| m == k);
        let all = elements.iter().filter(|e| !e.exiting);
        all.filter(|e| e.key.as_deref().is_some_and(mine)).collect()
    }
}

impl Window {
    /// The marks nobody sees on the changed words of a block, or of a part of its decision.
    pub(crate) fn changed_words(&self, block: &str, at: Option<&Drawn>) -> Marks {
        let field = at.map(|d| (d.kind, d.option));
        let Some(u) = self.changes.unread(block) else {
            return Vec::new();
        };
        let mut n = 0;
        let mut out = Marks::new();
        for (f, ranges) in &u.places.words {
            for r in ranges {
                n += 1;
                if *f == field {
                    let mark = Highlight::new().bg(Color::TRANSPARENT);
                    out.push((vec![r.clone()], mark.key(format!("{CHANGED}{n}-{block}"))));
                }
            }
        }
        out
    }
}
