//! The task list of a decision, line by line (SPEC §3): which lines are its items and which
//! belong inside one. An item goes on over nested lists, blank lines, tables and code while
//! their lines are indented under it, as in Markdown.

use super::decision::{BodyLine, Lines, own_text};

/// One item of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item<'a> {
    /// `[x]` or `[ ]`; `None` with no box.
    pub checked: Option<bool>,
    /// The first line after the box, without spaces around it.
    pub rest: &'a str,
    pub lines: Lines,
}

/// The first line of an item.
struct Head<'a> {
    checked: Option<bool>,
    rest: &'a str,
    /// The column of the marker, and the one its text starts at: what is indented to it
    /// is inside the item.
    column: usize,
    inside: usize,
}

impl Head<'_> {
    fn own(&self) -> bool {
        own_text(self.rest).is_some()
    }
}

/// The column of the first character that is not a space or a tab.
fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .fold(0, |at, c| if c == '\t' { at + 4 - at % 4 } else { at + 1 })
}

/// `line` without its first `columns` columns of indent.
pub fn dedent(line: &str, columns: usize) -> String {
    let mut at = 0;
    for (i, c) in line.char_indices() {
        match c {
            _ if at >= columns => return format!("{}{}", " ".repeat(at - columns), &line[i..]),
            ' ' => at += 1,
            '\t' => at += 4 - at % 4,
            _ => return line[i..].to_string(),
        }
    }
    " ".repeat(at.saturating_sub(columns))
}

/// Lines under the first one of an item, without the indent they share.
pub fn undented<'a>(lines: impl Iterator<Item = &'a str> + Clone) -> Vec<String> {
    let filled = lines.clone().filter(|l| !l.trim().is_empty());
    let shared = filled.map(indent).min().unwrap_or(0);
    lines.map(|l| dedent(l, shared)).collect()
}

/// A list item line: `- [x] rest`, `* rest`.
fn head<'a>(line: &BodyLine<'a>) -> Option<Head<'a>> {
    let t = line.text;
    let column = t.len() - t.trim_start_matches(' ').len();
    let t = &t[column..];
    if line.code || column > 3 || !t.starts_with(['-', '*', '+']) || !t[1..].starts_with([' ', '\t']) {
        return None;
    }
    let after = t[1..].len() - t[1..].trim_start().len();
    let t = t[1..].trim_start();
    let boxed = |m: &str| t.strip_prefix(m).filter(|r| r.is_empty() || r.starts_with([' ', '\t']));
    let (checked, rest) = if let Some(r) = boxed("[ ]") {
        (Some(false), r)
    } else if let Some(r) = boxed("[x]").or_else(|| boxed("[X]")) {
        (Some(true), r)
    } else {
        (None, t)
    };
    Some(Head {
        checked,
        rest: rest.trim(),
        column,
        inside: column + 1 + if after > 4 || t.is_empty() { 1 } else { after },
    })
}

/// The last line of the item that starts at `from`: the lines right after it indented by two
/// or more, and after a blank line the ones indented to its text.
fn end_of(lines: &[BodyLine], from: usize, h: &Head) -> usize {
    // An own line with no answer takes nothing over a blank line: that is the reason.
    let empty_own = h.checked != Some(true) && own_text(h.rest) == Some("");
    let mut last = from;
    for (i, l) in lines.iter().enumerate().skip(from + 1) {
        if l.text.trim().is_empty() {
            continue;
        }
        let blank = i > last + 1;
        let at = indent(l.text);
        let sibling = head(l).is_some_and(|n| n.column < h.inside);
        let under = if blank || l.code { h.inside } else { 2 };
        if sibling || at < under || (blank && empty_own) {
            break;
        }
        last = i;
    }
    last
}

/// Only items with a box stand between the one at `at` and an `own:` line.
fn own_ahead(lines: &[BodyLine], mut at: usize) -> bool {
    while let Some(h) = lines.get(at).and_then(head) {
        if h.own() {
            return true;
        }
        if h.checked.is_none() {
            return false;
        }
        at = end_of(lines, at, &h) + 1;
        while lines.get(at).is_some_and(|l| l.text.trim().is_empty()) {
            at += 1;
        }
    }
    false
}

/// `text` starts with an item that a list with no `own:` before it could take for its own.
pub fn joins_the_list(text: &str) -> bool {
    let text = text.split('\n').next().unwrap_or_default();
    head(&BodyLine { text, code: false }).is_some_and(|h| h.own() || h.checked.is_some())
}

/// The items of the list whose first item is at `from`, and whether it is a decision's list:
/// it has a box or `own:`.
fn run<'a>(lines: &[BodyLine<'a>], from: usize) -> (Vec<Item<'a>>, bool) {
    let mut items: Vec<Item> = Vec::new();
    let (mut own, mut loose, mut marked) = (false, false, false);
    let mut at = from;
    while let Some(h) = lines.get(at).and_then(head) {
        let last = end_of(lines, at, &h);
        own |= h.own();
        marked |= h.checked.is_some() || h.own();
        loose |= lines[at..=last].iter().any(|l| l.text.trim().is_empty());
        items.push(Item {
            checked: h.checked,
            rest: h.rest,
            lines: (at, last),
        });
        let Some(next) = (last + 1..lines.len()).find(|&i| !lines[i].text.trim().is_empty()) else {
            break;
        };
        // Over a blank line the list goes on only to `own:` or a box, and to a box only where
        // the list is loose, not whole yet or has its `own:` still ahead: a task list after a
        // tight list is the reason, as in older files. Plain items before the first box are a
        // list of the question.
        if next > last + 1 {
            let goes_on = head(&lines[next]).is_some_and(|n| {
                let whole = !loose && items.len() > 1 && !own_ahead(lines, next);
                n.own() || (n.checked.is_some() && marked && !whole)
            });
            if own || !goes_on {
                break;
            }
            loose = true;
        }
        at = next;
    }
    (items, marked)
}

/// The decision's list: the first one in the body that has a box or `own:`.
pub fn find<'a>(lines: &[BodyLine<'a>]) -> Vec<Item<'a>> {
    let mut at = 0;
    while at < lines.len() {
        if head(&lines[at]).is_none() {
            at += 1;
            continue;
        }
        let (items, marked) = run(lines, at);
        if marked {
            return items;
        }
        at = items.last().map_or(at, |i| i.lines.1) + 1;
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn items(s: &str) -> Vec<Lines> {
        let body: Vec<BodyLine> = s.split('\n').map(|text| BodyLine { text, code: false }).collect();
        find(&body).iter().map(|i| i.lines).collect()
    }

    #[rstest]
    #[case("- [ ] a\n  - [x] nested\n  - more\n- [ ] b", &[(0, 2), (3, 3)])]
    #[case("- [ ] a\n\n  second\n\n  third\n- [ ] b", &[(0, 4), (5, 5)])]
    #[case("- [ ] a\n\n  second\n\n- [ ] b\n\nreason", &[(0, 2), (4, 4)])]
    #[case("- [ ] a\n- [ ] b\n\n- [ ] of the reason", &[(0, 0), (1, 1)])]
    #[case("- [ ] a\n\n- [ ] b\n\n- [ ] c\n\n- own:\n\n- [ ] of the reason", &[(0, 0), (2, 2), (4, 4), (6, 6)])]
    #[case("- [ ] a\n  - in a\n\n- [ ] b\n  - in b\n\n- [ ] c\n\nreason", &[(0, 1), (3, 4), (6, 6)])]
    #[case("- [ ] a\n- [ ] b\n\n- [ ] c\n- [x] own: d", &[(0, 0), (1, 1), (3, 3), (4, 4)])]
    #[case("- [ ] a\n- [ ] b\n\n- [ ] of the reason\n\nwords\n\n- own: d", &[(0, 0), (1, 1)])]
    #[case("- [ ] a\n\n- [ ] b\n\n- of the reason", &[(0, 0), (2, 2)])]
    #[case("- [ ] a\n- [ ] b\n- own:\n\n  indented reason", &[(0, 0), (1, 1), (2, 2)])]
    #[case("- of the\n- question\n\n- [ ] a\n- [ ] b", &[(3, 3), (4, 4)])]
    #[case("- of the\n- question\n\n- [ ] a\n- [ ] b\n- own:", &[(3, 3), (4, 4), (5, 5)])]
    #[case("- of the question\n\n- [ ] a\n\n- [ ] b\n\n- own:", &[(2, 2), (4, 4), (6, 6)])]
    #[case("- of the\n\n  question\n- too\n\n- [ ] a\n- [ ] b", &[(5, 5), (6, 6)])]
    #[case(" - [ ] a\n - [ ] b\n   - in b", &[(0, 0), (1, 2)])]
    #[case("- [ ] a\n\t- in a\n- [ ] b", &[(0, 1), (2, 2)])]
    fn lines_indented_under_an_item_are_inside_it(#[case] body: &str, #[case] want: &[Lines]) {
        assert_eq!(items(body), want);
    }

    #[rstest]
    #[case(&["    a", "      b"], &["a", "  b"])]
    #[case(&["\ta", "", "\t\tb"], &["a", "", "\tb"])]
    #[case(&["  a", "    ", "  b"], &["a", "  ", "b"])]
    fn the_shared_indent_goes_and_the_rest_stays(#[case] lines: &[&str], #[case] want: &[&str]) {
        assert_eq!(undented(lines.iter().copied()), want);
    }
}
