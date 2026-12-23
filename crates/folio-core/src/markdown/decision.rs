//! A decision's body (SPEC §3): the question, the options as a task list (`[x]` chosen,
//! `{rec}` recommended, a label before `)` of at most 3 characters), `- own:` and the
//! reason after the list. A decision has one `[x]`: with an own answer it stands there, not at
//! the option the answer replaced. An older folio marked both; the own answer wins.

use super::attrs::{AttrList, Tok, trailing};
use crate::model::{Author, Decision, DecisionOption};

/// Lines `first..=last` of the body.
pub type Lines = (usize, usize);

/// Where the parts of a decision are, by body line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub question: Option<Lines>,
    pub items: Vec<Lines>,
    /// Which items have `[x]` in the source.
    pub checked: Vec<bool>,
    pub own: Option<Lines>,
    pub reason: Option<Lines>,
}

/// A body line: its text and whether it is inside code.
pub struct BodyLine<'a> {
    pub text: &'a str,
    pub code: bool,
}

struct Item<'a> {
    checked: Option<bool>,
    rest: &'a str,
}

/// A list item line: `- [x] rest`, `* rest`.
fn item<'a>(line: &BodyLine<'a>) -> Option<Item<'a>> {
    if line.code {
        return None;
    }
    let t = line.text;
    let indent = t.len() - t.trim_start_matches(' ').len();
    let t = &t[indent..];
    if indent > 3 || !t.starts_with(['-', '*', '+']) || !t[1..].starts_with([' ', '\t']) {
        return None;
    }
    let t = t[1..].trim_start();
    let boxed = |m: &str| t.strip_prefix(m).filter(|r| r.is_empty() || r.starts_with([' ', '\t']));
    let (checked, rest) = if let Some(r) = boxed("[ ]") {
        (Some(false), r)
    } else if let Some(r) = boxed("[x]").or_else(|| boxed("[X]")) {
        (Some(true), r)
    } else {
        (None, t)
    };
    Some(Item {
        checked,
        rest: rest.trim(),
    })
}

fn own_text(rest: &str) -> Option<&str> {
    rest.strip_prefix("own:").map(str::trim)
}

fn continuation(line: &BodyLine) -> bool {
    !line.code && line.text.starts_with("  ") && !line.text.trim().is_empty() && item(line).is_none()
}

fn trimmed(lines: &[BodyLine], from: usize, to: usize) -> Option<Lines> {
    let first = (from..to).find(|&i| !lines[i].text.trim().is_empty())?;
    let last = (from..to).rev().find(|&i| !lines[i].text.trim().is_empty())?;
    Some((first, last))
}

fn join(lines: &[BodyLine], r: Option<Lines>) -> String {
    r.map(|(a, b)| lines[a..=b].iter().map(|l| l.text).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default()
}

/// The text of an item and its continuation lines.
fn item_text(first: &str, lines: &[BodyLine], (a, b): Lines) -> String {
    let mut out = first.to_string();
    for l in &lines[a + 1..=b] {
        out.push('\n');
        out.push_str(l.text.trim_start());
    }
    out
}

/// The label, the text and `{rec}` of an option. A trailing brace counts only when it
/// holds `rec` and `label=…` alone.
fn option(rest: &str, number: usize) -> (String, String, bool) {
    let mut text = rest;
    let mut label = None;
    let mut rec = false;
    if let Some((attrs, at)) = trailing(rest)
        && attrs
            .tokens
            .iter()
            .all(|t| t.tok == Tok::Word("rec".into()) || matches!(&t.tok, Tok::Pair(k, _) if k == "label"))
        && !attrs.tokens.is_empty()
    {
        rec = attrs.has_word("rec");
        label = attrs.pair("label").map(str::to_string);
        text = rest[..at].trim_end();
    }
    if let Some(label) = label {
        return (label, text.to_string(), rec);
    }
    match text.split_once(')') {
        Some((l, t)) if !l.is_empty() && l.chars().count() <= 3 && !l.contains(char::is_whitespace) => {
            (l.to_string(), t.trim().to_string(), rec)
        }
        _ => (number.to_string(), text.to_string(), rec),
    }
}

/// Parses a decision body. Problems come back as (body line, message).
pub fn parse(lines: &[BodyLine]) -> (Decision, Layout, Vec<(usize, String)>) {
    let mut problems = Vec::new();
    let mut layout = Layout::default();
    let mut d = Decision {
        question: String::new(),
        options: Vec::new(),
        chosen: None,
        own: None,
        recommended: None,
        reason: String::new(),
        decided_by: Author::Agent,
        confirmed_at: None,
        waits: None,
        product: false,
    };
    // The list: the first run of list lines that has a task item or `own:`.
    let marked = lines
        .iter()
        .position(|l| item(l).is_some_and(|i| i.checked.is_some() || own_text(i.rest).is_some()));
    let Some(marked) = marked else {
        layout.question = trimmed(lines, 0, lines.len());
        d.question = join(lines, layout.question);
        return (d, layout, problems);
    };
    let in_list = |l: &BodyLine| item(l).is_some() || continuation(l);
    let mut start = marked;
    while start > 0 && in_list(&lines[start - 1]) {
        start -= 1;
    }
    while item(&lines[start]).is_none() {
        start += 1;
    }
    let mut end = marked;
    while end + 1 < lines.len() && in_list(&lines[end + 1]) {
        end += 1;
    }
    layout.question = trimmed(lines, 0, start);
    layout.reason = trimmed(lines, end + 1, lines.len());
    d.question = join(lines, layout.question);
    d.reason = join(lines, layout.reason);
    let mut i = start;
    while i <= end {
        let mut j = i;
        while j < end && continuation(&lines[j + 1]) {
            j += 1;
        }
        let it = item(&lines[i]).expect("a list line");
        if let Some(own) = own_text(it.rest) {
            if layout.own.is_some() {
                problems.push((i, "a decision has one own: line".to_string()));
            }
            layout.own = Some((i, j));
            let text = item_text(own, lines, (i, j));
            let empty_unchecked = it.checked.is_none() && text.is_empty();
            if it.checked != Some(false) && !empty_unchecked {
                d.own = Some(text);
            }
        } else {
            let (label, first, rec) = option(it.rest, d.options.len() + 1);
            let n = d.options.len();
            if it.checked == Some(true) {
                if d.chosen.is_some() {
                    problems.push((i, "a decision has at most one [x]".to_string()));
                } else {
                    d.chosen = Some(n);
                }
            }
            if rec {
                if d.recommended.is_some() {
                    problems.push((i, "a decision has at most one {rec}".to_string()));
                } else {
                    d.recommended = Some(n);
                }
            }
            d.options.push(DecisionOption {
                label,
                text: item_text(&first, lines, (i, j)),
            });
            layout.items.push((i, j));
            layout.checked.push(it.checked == Some(true));
        }
        i = j + 1;
    }
    if d.own.is_some() {
        d.chosen = None;
    }
    if !(2..=6).contains(&d.options.len()) {
        problems.push((start, format!("a decision has 2 to 6 options, not {}", d.options.len())));
    }
    let mut labels: Vec<&str> = d.options.iter().map(|o| o.label.as_str()).collect();
    labels.sort();
    if labels.windows(2).any(|w| w[0] == w[1]) {
        problems.push((start, "option labels are unique".to_string()));
    }
    (d, layout, problems)
}

/// Continuation lines of a multi-line text, indented under the item.
fn with_continuation(first: String, text: &str) -> Vec<String> {
    let mut lines = text.split('\n');
    let mut out = vec![format!("{first}{}", lines.next().unwrap_or(""))];
    out.extend(lines.map(|l| format!("  {l}")));
    out
}

/// The label reads back from `label) text`.
fn short_label(label: &str) -> bool {
    !label.is_empty() && label.chars().count() <= 3 && !label.contains(|c: char| c.is_whitespace() || c == ')')
}

/// Option `i` has the decision's `[x]`: it is the choice, and no own answer replaced it.
pub fn marked(d: &Decision, i: usize) -> bool {
    d.own.is_none() && d.chosen == Some(i)
}

/// One option line (and its continuation lines).
pub fn render_option(d: &Decision, i: usize) -> Vec<String> {
    let o = &d.options[i];
    let mark = if marked(d, i) { "[x]" } else { "[ ]" };
    let number = (i + 1).to_string();
    let reads_labelled = matches!(o.text.split_once(')'), Some((l, _)) if short_label(l));
    let mut brace = AttrList::default();
    let head = if o.label == number && !reads_labelled {
        String::new()
    } else if short_label(&o.label) {
        format!("{}) ", o.label)
    } else {
        brace.set_pair("label", Some(&o.label));
        String::new()
    };
    if d.recommended == Some(i) {
        brace.set_word("rec", true);
    }
    let mut lines = with_continuation(format!("- {mark} {head}"), &o.text);
    if !brace.tokens.is_empty() {
        let last = lines.last_mut().expect("one line");
        last.push(' ');
        last.push_str(&brace.render());
    }
    lines
}

/// The own line.
pub fn render_own(d: &Decision) -> Vec<String> {
    match &d.own {
        Some(t) => with_continuation("- [x] own: ".to_string(), t)
            .into_iter()
            .map(|l| l.trim_end().to_string())
            .collect(),
        None => vec!["- own:".to_string()],
    }
}

fn text_lines(s: &str) -> Vec<String> {
    if s.is_empty() {
        Vec::new()
    } else {
        s.split('\n').map(str::to_string).collect()
    }
}

pub fn render_question(d: &Decision) -> Vec<String> {
    text_lines(&d.question)
}

pub fn render_reason(d: &Decision) -> Vec<String> {
    text_lines(&d.reason)
}

/// The whole body.
pub fn render(d: &Decision) -> Vec<String> {
    let mut out = render_question(d);
    if !out.is_empty() {
        out.push(String::new());
    }
    for i in 0..d.options.len() {
        out.extend(render_option(d, i));
    }
    out.extend(render_own(d));
    let reason = render_reason(d);
    if !reason.is_empty() {
        out.push(String::new());
        out.extend(reason);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(s: &str) -> Vec<BodyLine<'_>> {
        s.split('\n').map(|text| BodyLine { text, code: false }).collect()
    }

    const SPEC: &str = "Как назвать инструмент?\n\n- [x] а) folio — лист с пометками\n- [ ] б) quill — перо {rec}\n- [ ] в) margin — поля\n- own:\n\nМне ближе б), но это вкус.";

    #[test]
    fn the_spec_example_reads_as_a_decision() {
        let (d, layout, problems) = parse(&body(SPEC));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d.question, "Как назвать инструмент?");
        let labels: Vec<&str> = d.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["а", "б", "в"]);
        assert_eq!(d.options[1].text, "quill — перо");
        assert_eq!((d.chosen, d.recommended, d.own.as_deref()), (Some(0), Some(1), None));
        assert_eq!(d.reason, "Мне ближе б), но это вкус.");
        assert_eq!(layout.items, [(2, 2), (3, 3), (4, 4)]);
        assert_eq!(render(&d).join("\n"), SPEC);
    }

    #[test]
    fn long_labels_numbers_and_own_answers_render_back() {
        let src = "Where?\n\n- [ ] In the Board. {rec label=SQLite}\n- [ ] Files\n- [x] own: In git.";
        let (d, _, problems) = parse(&body(src));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d.options[0].label, "SQLite");
        assert_eq!(d.options[1].label, "2");
        assert_eq!(d.own.as_deref(), Some("In git."));
        let again = render(&d).join("\n");
        let (d2, _, _) = parse(&body(&again));
        assert_eq!(d2, d);
    }

    #[test]
    fn two_marks_and_one_option_are_problems() {
        let (_, _, p) = parse(&body("Q\n\n- [x] a) one\n- [x] b) two"));
        assert_eq!(p.len(), 1);
        let (_, _, p) = parse(&body("Q\n\n- [ ] a) one"));
        assert_eq!(p.len(), 1);
    }
}
