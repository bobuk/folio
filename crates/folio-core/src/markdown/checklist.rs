//! The task lists of an ordinary Markdown file that may become decisions: lists at the top
//! level, outside code, HTML and quotes, whose every item has a box. Nothing here reads
//! folio's own marks: `{rec}` or `own:` in an item are its words.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use super::lines::Line;
use super::list::undented;
use crate::model::DecisionOption;

/// How many options a decision has.
pub const SIZES: std::ops::RangeInclusive<usize> = 2..=6;

/// An item with a box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    /// Its first and last line in the file.
    pub lines: (usize, usize),
    /// The byte of the character in the box.
    pub mark: usize,
    pub checked: bool,
    /// Its words, with the lines under the first one.
    pub words: String,
}

/// A list of boxes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct List {
    pub items: Vec<Item>,
}

impl List {
    pub fn lines(&self) -> (usize, usize) {
        (self.items[0].lines.0, self.items[self.items.len() - 1].lines.1)
    }

    pub fn marked(&self) -> Vec<bool> {
        self.items.iter().map(|i| i.checked).collect()
    }

    /// The label and the text of every item, when each has its own label: only then a label is
    /// no word of the text.
    fn labels(&self) -> Option<Vec<(&str, &str)>> {
        let all: Vec<_> = self.items.iter().map(|i| label(&i.words)).collect::<Option<_>>()?;
        let distinct = (0..all.len()).all(|i| all[..i].iter().all(|l| l.0 != all[i].0));
        distinct.then_some(all)
    }

    /// The byte of `src` where the text of option `i` starts: after the box, and after the
    /// label that [`List::options`] takes off.
    pub fn text_start(&self, src: &str, i: usize) -> usize {
        let words = |at: usize| src.len() - src[at..].trim_start().len();
        // The character in the box is one byte, and so is the bracket after it.
        let start = words(self.items[i].mark + 2);
        match self.labels() {
            Some(all) => words(start + all[i].0.len() + 1),
            None => start,
        }
    }

    /// The options: short labels as `a)` when every item has its own one, else numbers.
    pub fn options(&self) -> Vec<DecisionOption> {
        let own = self.labels();
        let option = |(i, it): (usize, &Item)| {
            let (label, text) = match own.as_ref().map(|all| all[i]) {
                Some((l, t)) => (l.to_string(), t.to_string()),
                None => ((i + 1).to_string(), it.words.clone()),
            };
            DecisionOption { id: None, label, text }
        };
        self.items.iter().enumerate().map(option).collect()
    }
}

/// `a) words`: a label of up to 3 letters or digits.
fn label(words: &str) -> Option<(&str, &str)> {
    let (l, t) = words.split_once(')')?;
    let short = (1..=3).contains(&l.chars().count()) && l.chars().all(char::is_alphanumeric);
    (short && !t.trim().is_empty()).then(|| (l, t.trim_start()))
}

/// What is being read: an item's bytes and its box.
type Reading = (Range<usize>, Option<(Range<usize>, bool)>);

/// The lists of `src[from..]` with a box in every item, of any length.
pub(crate) fn find(src: &str, from: usize, lines: &[Line]) -> Vec<List> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut list: Option<Vec<Reading>> = None;
    for (event, r) in Parser::new_ext(&src[from..], options).into_offset_iter() {
        let r = r.start + from..r.end + from;
        match event {
            Event::Start(tag) => {
                match (&tag, depth, &mut list) {
                    (Tag::List(_), 0, _) => list = Some(Vec::new()),
                    (Tag::Item, 1, Some(l)) => l.push((r, None)),
                    _ => {}
                }
                depth += 1;
            }
            Event::End(end) => {
                depth = depth.saturating_sub(1);
                if let (TagEnd::List(_), 0) = (end, depth) {
                    out.extend(list.take().and_then(|l| read(src, lines, &l)));
                }
            }
            // In a tight item, or in the paragraph of a loose one; deeper it is of a nested list.
            Event::TaskListMarker(checked) if matches!(depth, 2 | 3) => {
                if let Some((_, b @ None)) = list.as_mut().and_then(|l| l.last_mut()) {
                    *b = Some((r, checked));
                }
            }
            _ => {}
        }
    }
    out
}

fn read(src: &str, lines: &[Line], found: &[Reading]) -> Option<List> {
    let line = |at: usize| {
        lines
            .partition_point(|l| l.next <= at)
            .min(lines.len().saturating_sub(1))
    };
    let item = |(r, mark): &Reading| {
        let (b, checked) = mark.as_ref()?;
        let first = line(b.start);
        let end = line(r.end.saturating_sub(1).max(b.start));
        let last = (first..=end).rev().find(|&i| !lines[i].blank(src))?;
        let head = src[b.end..lines[first].end].trim();
        let under = undented(lines[first + 1..=last].iter().map(|l| l.text(src)));
        let words: Vec<&str> = std::iter::once(head).chain(under.iter().map(String::as_str)).collect();
        let words = words.join("\n").trim().to_string();
        (!words.is_empty()).then_some(Item {
            lines: (first, last),
            mark: b.start + 1,
            checked: *checked,
            words,
        })
    };
    let items: Vec<Item> = found.iter().map(item).collect::<Option<_>>()?;
    (!items.is_empty()).then_some(List { items })
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::super::lines::split;
    use super::*;

    fn lists(src: &str) -> Vec<Vec<(bool, String)>> {
        let of = |l: &List| l.items.iter().map(|i| (i.checked, i.words.clone())).collect();
        find(src, 0, &split(src, 0)).iter().map(of).collect()
    }

    #[rstest]
    #[case::tight("- [ ] a\n- [x] b\n", &[(false, "a"), (true, "b")])]
    #[case::loose("- [ ] a\n\n- [X] b", &[(false, "a"), (true, "b")])]
    #[case::numbered("1. [ ] a\n2. [ ] b\n", &[(false, "a"), (false, "b")])]
    #[case::nested("- [ ] a\n  - [x] in a\n- [ ] b\n", &[(false, "a\n- [x] in a"), (false, "b")])]
    #[case::crlf("- [ ] a\r\n  more\r\n- [ ] b\r\n", &[(false, "a\nmore"), (false, "b")])]
    #[case::folio_words("- [ ] a {rec #o0001}\n- [ ] own: b", &[(false, "a {rec #o0001}"), (false, "own: b")])]
    fn a_list_with_a_box_in_every_item_is_read(#[case] src: &str, #[case] want: &[(bool, &str)]) {
        let want: Vec<(bool, String)> = want.iter().map(|(c, w)| (*c, w.to_string())).collect();
        assert_eq!(lists(src), [want]);
    }

    #[rstest]
    #[case::code("```\n- [ ] a\n- [ ] b\n```\n")]
    #[case::indented_code("text\n\n    - [ ] a\n    - [ ] b\n")]
    #[case::quote("> - [ ] a\n> - [ ] b\n")]
    #[case::html("<div>\n- [ ] a\n- [ ] b\n</div>\n")]
    #[case::mixed("- [ ] a\n- b\n")]
    #[case::no_boxes("- a\n- b\n")]
    #[case::inside_an_item("- a\n  - [ ] b\n  - [ ] c\n")]
    fn other_lists_are_not_offered(#[case] src: &str) {
        assert!(lists(src).is_empty());
    }

    #[rstest]
    #[case("- [ ] a) one\n- [ ] b) two\n", &[("a", "one"), ("b", "two")])]
    #[case("- [ ] a) one\n- [ ] a) two\n", &[("1", "a) one"), ("2", "a) two")])]
    #[case("- [ ] a) one\n- [ ] two\n", &[("1", "a) one"), ("2", "two")])]
    #[case("- [ ] (x) one\n- [ ] f(x) two\n", &[("1", "(x) one"), ("2", "f(x) two")])]
    fn labels_are_used_when_every_option_has_its_own(#[case] src: &str, #[case] want: &[(&str, &str)]) {
        let options = find(src, 0, &split(src, 0))[0].options();
        let got: Vec<(&str, &str)> = options.iter().map(|o| (o.label.as_str(), o.text.as_str())).collect();
        assert_eq!(got, want);
    }
}
