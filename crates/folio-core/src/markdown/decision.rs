//! A decision's body (SPEC §3): the question, the options as a task list (`[x]` chosen, a
//! label before `)` of at most 3 characters, a brace at the end of the option's first line with
//! `rec` for the recommended one, `label=…` and the option's id `#o0001`), `- own:` and the
//! reason after the list. A text of many lines goes on indented under its item ([`super::list`]
//! says how far). A decision has one `[x]`: with an own answer it stands there, not at the
//! option the answer replaced. An older folio marked both; the own answer wins.

use super::Severity;
use super::attrs::{AttrList, Tok, trailing};
use super::list::{self, Item, undented};
use super::render::text_body;
use crate::model::{Author, Decision, DecisionOption, OptionId};

/// Lines `first..=last` of the body.
pub type Lines = (usize, usize);

/// Where an option is: its lines, and the places in its first one that change alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionPlace {
    pub lines: Lines,
    /// `[x]` or `[ ]` in the source.
    pub checked: Option<bool>,
    /// The byte of the character in the box.
    pub mark: usize,
    /// The brace with the option's attributes and the byte it starts at.
    pub brace: Option<(usize, AttrList)>,
    /// The byte the first line's words end at (a brace among them).
    pub end: usize,
}

/// Where the parts of a decision are, by body line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub question: Option<Lines>,
    pub items: Vec<OptionPlace>,
    pub own: Option<Lines>,
    pub reason: Option<Lines>,
}

/// A body line: its text and whether it is inside code.
pub struct BodyLine<'a> {
    pub text: &'a str,
    pub code: bool,
}

/// A problem at a body line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub severity: Severity,
    pub rule: &'static str,
    pub message: String,
}

pub fn own_text(rest: &str) -> Option<&str> {
    rest.strip_prefix("own:").map(str::trim)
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

/// The text of an item: `first` and the lines under it without the indent they share. With an
/// empty first line the text starts on the next one.
fn item_text(first: &str, lines: &[BodyLine], (a, b): Lines) -> String {
    let under = undented(lines[a + 1..=b].iter().map(|l| l.text));
    let skip = if first.is_empty() {
        under.iter().take_while(|l| l.trim().is_empty()).count()
    } else {
        0
    };
    let first = (!first.is_empty()).then(|| first.to_string());
    let all: Vec<String> = first.into_iter().chain(under.into_iter().skip(skip)).collect();
    all.join("\n")
}

/// The attributes at the end of an option's first line. A brace counts when it has an option
/// id (its other attributes are kept), or holds `rec` and `label=…` alone; any other is text.
fn option_attrs(rest: &str) -> Option<(AttrList, usize)> {
    let (attrs, at) = trailing(rest)?;
    let known = |t: &Tok| *t == Tok::Word("rec".into()) || matches!(t, Tok::Pair(k, _) if k == "label");
    let plain = !attrs.tokens.is_empty() && attrs.tokens.iter().all(|t| known(&t.tok));
    (plain || option_id(&attrs).is_some()).then_some((attrs, at))
}

fn option_id(attrs: &AttrList) -> Option<OptionId> {
    attrs.id().and_then(|id| id.parse().ok())
}

/// The label and the text on an option's first line, without its brace.
fn label_and_text(text: &str, label: Option<&str>, number: usize) -> (String, String) {
    if let Some(label) = label {
        return (label.to_string(), text.to_string());
    }
    match text.split_once(')') {
        Some((l, t)) if short_label(l) => (l.to_string(), t.trim().to_string()),
        _ => (number.to_string(), text.to_string()),
    }
}

/// Parses a decision body.
pub fn parse(lines: &[BodyLine]) -> (Decision, Layout, Vec<Problem>) {
    let mut problems = Vec::new();
    let mut problem = |line: usize, severity: Severity, rule: &'static str, message: String| {
        problems.push(Problem {
            line,
            severity,
            rule,
            message,
        });
    };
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
    let items = list::find(lines);
    let (Some(first), Some(last)) = (items.first(), items.last()) else {
        layout.question = trimmed(lines, 0, lines.len());
        d.question = join(lines, layout.question);
        return (d, layout, problems);
    };
    let start = first.lines.0;
    layout.question = trimmed(lines, 0, start);
    layout.reason = trimmed(lines, last.lines.1 + 1, lines.len());
    d.question = join(lines, layout.question);
    d.reason = join(lines, layout.reason);
    for it in &items {
        let at = it.lines.0;
        if let Some(own) = own_text(it.rest) {
            if layout.own.is_some() {
                problem(at, Severity::Error, "decision", "a decision has one own: line".into());
            }
            layout.own = Some(it.lines);
            let text = item_text(own, lines, it.lines);
            let empty_unchecked = it.checked.is_none() && text.is_empty();
            if it.checked != Some(false) && !empty_unchecked {
                d.own = Some(text);
            }
            continue;
        }
        let n = d.options.len();
        let (place, option, rec) = read_option(lines, it, n + 1);
        if it.checked == Some(true) {
            if d.chosen.is_some() {
                problem(at, Severity::Error, "decision", "a decision has at most one [x]".into());
            } else {
                d.chosen = Some(n);
            }
        }
        if rec {
            if d.recommended.is_some() {
                problem(
                    at,
                    Severity::Error,
                    "decision",
                    "a decision has at most one {rec}".into(),
                );
            } else {
                d.recommended = Some(n);
            }
        }
        if let Some(id) = &option.id
            && d.options.iter().any(|o| o.id.as_ref() == Some(id))
        {
            problem(
                at,
                Severity::Error,
                "option.duplicate",
                format!("option {id} is there twice"),
            );
        }
        if let Some((attrs, _)) = trailing(it.rest)
            && let Some(id) = attrs.id()
            && option_id(&attrs).is_none()
        {
            problem(
                at,
                Severity::Warning,
                "option.id",
                format!("#{id} is not an option id (o and 4 characters), so the brace is text"),
            );
        }
        d.options.push(option);
        layout.items.push(place);
    }
    if d.own.is_some() {
        d.chosen = None;
    }
    if !(2..=6).contains(&d.options.len()) {
        let message = format!("a decision has 2 to 6 options, not {}", d.options.len());
        problem(start, Severity::Error, "decision", message);
    }
    let mut labels: Vec<&str> = d.options.iter().map(|o| o.label.as_str()).collect();
    labels.sort();
    if labels.windows(2).any(|w| w[0] == w[1]) {
        problem(start, Severity::Error, "decision", "option labels are unique".into());
    }
    (d, layout, problems)
}

fn read_option(lines: &[BodyLine], it: &Item, number: usize) -> (OptionPlace, DecisionOption, bool) {
    let line = lines[it.lines.0].text;
    let end = line.trim_end().len();
    let attrs = option_attrs(it.rest);
    let words = attrs.as_ref().map_or(it.rest, |(_, at)| it.rest[..*at].trim_end());
    let a = attrs.as_ref().map(|(a, _)| a);
    let (label, first) = label_and_text(words, a.and_then(|a| a.pair("label")), number);
    let option = DecisionOption {
        id: a.and_then(option_id),
        label,
        text: item_text(&first, lines, it.lines),
    };
    let rec = a.is_some_and(|a| a.has_word("rec"));
    let place = OptionPlace {
        lines: it.lines,
        checked: it.checked,
        mark: it.checked.and_then(|_| line.find('[')).map_or(0, |i| i + 1),
        brace: attrs.map(|(a, at)| (end - it.rest.len() + at, a)),
        end,
    };
    (place, option, rec)
}

/// The label reads back from `label) text`.
fn short_label(label: &str) -> bool {
    !label.is_empty() && label.chars().count() <= 3 && !label.contains(|c: char| c.is_whitespace() || c == ')')
}

/// A line that starts something else than a paragraph: an item, a quote, a heading, code.
pub fn starts_a_block(line: &str) -> bool {
    let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let numbered = number.len() < line.len() && number.starts_with([')', '.']);
    let marks = ["- ", "* ", "+ ", ">", "#", "|", "```", "~~~"];
    numbered || marks.iter().any(|m| line.starts_with(m))
}

/// The first line of a text would not read back, or not look the same, on the line of its
/// item: the text then starts on the next line.
fn starts_below(text: &str) -> bool {
    let Some((first, rest)) = text.split_once('\n') else {
        return false;
    };
    let mut filled = rest.split('\n').filter(|l| !l.trim().is_empty());
    first.trim() != first || starts_a_block(first) || filled.all(|l| l.starts_with([' ', '\t']))
}

/// An item: `head`, the text and the brace at the end of the first line.
fn item_lines(head: &str, text: &str, below: bool, brace: &AttrList) -> Vec<String> {
    let mut lines = text.split('\n');
    let first = if below { "" } else { lines.next().unwrap_or("") };
    let mut first = format!("{head}{first}").trim_end().to_string();
    if !brace.tokens.is_empty() {
        first.push(' ');
        first.push_str(&brace.render());
    }
    let mut out = vec![first];
    out.extend(lines.map(|l| if l.is_empty() { String::new() } else { format!("  {l}") }));
    out
}

/// Option `i` has the decision's `[x]`: it is the choice, and no own answer replaced it.
pub fn marked(d: &Decision, i: usize) -> bool {
    d.own.is_none() && d.chosen == Some(i)
}

/// The attributes of option `i` that change apart from its words, over the ones written.
pub fn state_attrs(d: &Decision, i: usize, base: Option<&AttrList>) -> AttrList {
    let mut a = base.cloned().unwrap_or_default();
    a.set_word("rec", d.recommended == Some(i));
    a.set_id(d.options[i].id.as_ref().map(OptionId::as_str));
    a
}

/// An option: its first line and the lines under it. `base`: the brace it had.
pub fn render_option(d: &Decision, i: usize, base: Option<&AttrList>) -> Vec<String> {
    let o = &d.options[i];
    let text = o.text.trim();
    let mark = if marked(d, i) { "[x]" } else { "[ ]" };
    let first = text.split('\n').next().unwrap_or("");
    let reads_labelled = matches!(first.split_once(')'), Some((l, _)) if short_label(l));
    let numbered = o.label == (i + 1).to_string();
    let short = !numbered && short_label(&o.label);
    let below = starts_below(text) || (!short && own_text(first).is_some());
    let in_brace = !short && (!numbered || (reads_labelled && !below));
    let mut label = base.cloned().unwrap_or_default();
    label.set_pair("label", in_brace.then_some(o.label.as_str()));
    let brace = state_attrs(d, i, Some(&label));
    // Words that end like an option's attributes stay words under a first line without them.
    let below = below || (brace.tokens.is_empty() && option_attrs(first).is_some());
    let head = if short {
        format!("- {mark} {}) ", o.label)
    } else {
        format!("- {mark} ")
    };
    item_lines(&head, text, below, &brace)
}

/// The own line.
pub fn render_own(d: &Decision) -> Vec<String> {
    match &d.own {
        Some(t) => item_lines("- [x] own: ", t.trim(), starts_below(t.trim()), &AttrList::default()),
        None => vec!["- own:".to_string()],
    }
}

/// An own answer as an item of an ordinary list, whose lines begin with `marker`.
pub fn render_answer(marker: &str, text: &str) -> Vec<String> {
    let text = text.trim();
    item_lines(marker, text, starts_below(text), &AttrList::default())
}

pub fn render_question(d: &Decision) -> Vec<String> {
    text_body(&d.question)
}

pub fn render_reason(d: &Decision) -> Vec<String> {
    text_body(&d.reason)
}

/// The whole body.
pub fn render(d: &Decision) -> Vec<String> {
    let mut out = render_question(d);
    if !out.is_empty() {
        out.push(String::new());
    }
    for i in 0..d.options.len() {
        out.extend(render_option(d, i, None));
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
        let places: Vec<Lines> = layout.items.iter().map(|i| i.lines).collect();
        assert_eq!(places, [(2, 2), (3, 3), (4, 4)]);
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
