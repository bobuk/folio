//! The sections of an ordinary Markdown file: every top-level heading starts one, and the text
//! before the first is one with no heading. The file has no ids, so folio makes them from the
//! headings and, where a person asked about the file, keeps them through edits by hand.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::lines::{Line, Shape};
use crate::model::ContentVersion;

/// The id of the text before the first heading.
const TOP: &str = "top";
/// The longest id made from a heading, in characters.
const LONGEST: usize = 40;

/// A section as it was at the last write of the annotations: how it is known again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// The version of its text.
    pub text: ContentVersion,
}

/// A section of the file.
#[derive(Clone, Debug)]
pub(crate) struct Sect {
    pub id: String,
    pub heading: Option<String>,
    /// Its lines after the heading without blank ones around them, `from..to` in the file.
    pub body: (usize, usize),
    pub text: String,
}

impl Sect {
    fn version(&self) -> ContentVersion {
        ContentVersion::of(&self.text)
    }

    pub fn known(&self) -> Known {
        Known {
            id: self.id.clone(),
            heading: self.heading.clone(),
            text: self.version(),
        }
    }
}

/// `from..to` without blank lines around it.
pub(crate) fn trim(src: &str, lines: &[Line], (from, to): (usize, usize)) -> (usize, usize) {
    let first = (from..to).find(|&i| !lines[i].blank(src)).unwrap_or(to);
    let last = (first..to)
        .rev()
        .find(|&i| !lines[i].blank(src))
        .map_or(first, |i| i + 1);
    (first, last)
}

pub(crate) fn join(src: &str, lines: &[Line], (from, to): (usize, usize)) -> String {
    let texts: Vec<&str> = lines[from..to].iter().map(|l| l.text(src)).collect();
    texts.join("\n")
}

/// The words of a heading: without the marks of its level, else as they are written.
fn words(src: &str, lines: &[Line]) -> String {
    let first = lines[0].text(src).trim();
    let hashes = first.len() - first.trim_start_matches('#').len();
    let after = &first[hashes..];
    if (1..=6).contains(&hashes) && (after.is_empty() || after.starts_with([' ', '\t'])) && lines.len() == 1 {
        let t = after.trim();
        let closed = t.trim_end_matches('#');
        let closing = closed.is_empty() || closed.ends_with([' ', '\t']);
        return if closing { closed.trim_end() } else { t }.to_string();
    }
    // An underlined heading: its last line is the line under it.
    let texts: Vec<&str> = lines[..lines.len() - 1].iter().map(|l| l.text(src).trim()).collect();
    texts.join(" ")
}

/// The sections of `src[from..]`, whose first line is `line`. They have no ids yet.
pub(crate) fn split(src: &str, from: usize, line: usize, lines: &[Line]) -> Vec<Sect> {
    let shape = Shape::of(src, from);
    let index = |at: usize| lines.partition_point(|l| l.next <= at);
    let heads: Vec<(usize, usize)> = shape
        .headings
        .iter()
        .map(|h| {
            let first = index(h.range.start);
            let end = lines[first..].iter().take_while(|l| l.start < h.range.end).count();
            (first, first + end.max(1))
        })
        .collect();
    let section = |heading: Option<String>, body: (usize, usize)| {
        let body = trim(src, lines, body);
        Sect {
            id: String::new(),
            heading,
            body,
            text: join(src, lines, body),
        }
    };
    let mut out = Vec::new();
    let before = trim(src, lines, (line, heads.first().map_or(lines.len(), |h| h.0)));
    if before.0 < before.1 {
        out.push(section(None, before));
    }
    for (i, &(first, body)) in heads.iter().enumerate() {
        let end = heads.get(i + 1).map_or(lines.len(), |h| h.0);
        let heading = words(src, &lines[first..body]);
        out.push(section(Some(heading), (body, end)));
    }
    out
}

/// An id of the letters and digits of a heading, of any language.
fn slug(heading: Option<&str>) -> String {
    let Some(heading) = heading else {
        return TOP.to_string();
    };
    let mut out = String::new();
    for c in heading.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.chars().take(LONGEST).collect();
    match out.trim_end_matches('-') {
        "" => "section".to_string(),
        s => s.to_string(),
    }
}

/// `base`, or with the first number from 2 that makes it free.
pub(crate) fn free(base: &str, taken: &BTreeSet<String>) -> String {
    let numbered = (2..).map(|n| format!("{base}-{n}"));
    let mut names = std::iter::once(base.to_string()).chain(numbered);
    names.find(|n| !taken.contains(n)).expect("numbers do not end")
}

/// Gives every section its id: the one it had in `known`, else a new one that nothing in
/// `reserved` has. A section is known again by its heading with its text, by its text under
/// another heading, or by its heading while no other section has the same one.
pub(crate) fn name(sections: &mut [Sect], known: &[Known], reserved: BTreeSet<String>) {
    let texts: Vec<ContentVersion> = sections.iter().map(Sect::version).collect();
    let blank: Vec<bool> = sections.iter().map(|s| s.text.is_empty()).collect();
    let headings: Vec<Option<String>> = sections.iter().map(|s| s.heading.clone()).collect();
    let mut left: Vec<&Known> = known.iter().collect();
    // The same sections of one kind go together in their order, when there are as many as were.
    type Same<'a> = &'a dyn Fn(usize, &Known) -> bool;
    let both: Same = &|i, k| k.text == texts[i] && k.heading == headings[i];
    let text: Same = &|i, k| k.text == texts[i] && !blank[i];
    let heading: Same = &|i, k| k.heading == headings[i];
    for same in [both, text, heading] {
        for i in 0..sections.len() {
            if !sections[i].id.is_empty() {
                continue;
            }
            let Some(&first) = left.iter().find(|k| same(i, k)) else {
                continue;
            };
            let then = left.iter().filter(|k| same(i, k)).count();
            let now: Vec<usize> = (0..sections.len())
                .filter(|&j| sections[j].id.is_empty() && same(j, first))
                .collect();
            if then != now.len() {
                continue;
            }
            for j in now {
                if let Some(at) = left.iter().position(|k| same(j, k)) {
                    sections[j].id = left.remove(at).id.clone();
                }
            }
        }
    }
    let mut taken = reserved;
    taken.extend(known.iter().map(|k| k.id.clone()));
    for s in sections.iter_mut().filter(|s| s.id.is_empty()) {
        s.id = free(&slug(s.heading.as_deref()), &taken);
        taken.insert(s.id.clone());
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::super::lines::split as lines;
    use super::*;

    fn sections(src: &str, known: &[Known]) -> Vec<Sect> {
        let mut out = split(src, 0, 0, &lines(src, 0));
        name(&mut out, known, BTreeSet::new());
        out
    }

    fn ids(src: &str, known: &[Known]) -> Vec<String> {
        sections(src, known).into_iter().map(|s| s.id).collect()
    }

    #[rstest]
    #[case("# Plan\n", "Plan", "plan")]
    #[case("## Что дальше? ##\n", "Что дальше?", "что-дальше")]
    #[case("# C#\n", "C#", "c")]
    #[case("#\n", "", "section")]
    #[case("Two\nlines\n===\n", "Two lines", "two-lines")]
    #[case("## Plan {#p1 .goal}\n", "Plan {#p1 .goal}", "plan-p1-goal")]
    fn a_heading_keeps_its_words_and_gives_the_id(#[case] src: &str, #[case] heading: &str, #[case] id: &str) {
        let s = &sections(src, &[])[0];
        assert_eq!((s.heading.as_deref(), s.id.as_str()), (Some(heading), id));
    }

    #[test]
    fn repeated_headings_get_numbers_that_no_heading_has() {
        assert_eq!(ids("# A\n\n# A\n\n# A 2\n\n# Top\n", &[]), ["a", "a-2", "a-2-2", "top"]);
    }

    #[rstest]
    #[case::above("# New\n\nn\n\n# A\n\none\n\n# A\n\ntwo\n", &["new", "a", "a-2"])]
    #[case::swapped("# A\n\ntwo\n\n# A\n\none\n", &["a-2", "a"])]
    #[case::renamed("# B\n\none\n\n# A\n\ntwo\n", &["a", "a-2"])]
    #[case::one_edited("# A\n\none\n\n# A\n\nother\n", &["a", "a-2"])]
    #[case::one_gone_one_edited("# A\n\nother\n", &["a-3"])]
    fn an_edit_by_hand_keeps_the_ids(#[case] now: &str, #[case] want: &[&str]) {
        let known: Vec<Known> = sections("# A\n\none\n\n# A\n\ntwo\n", &[])
            .iter()
            .map(Sect::known)
            .collect();
        assert_eq!(ids(now, &known), want);
    }
}
