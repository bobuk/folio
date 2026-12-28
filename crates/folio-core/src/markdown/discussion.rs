//! A discussion as ordinary Markdown for a clean copy: a quote with who said what, in simple
//! English. No ids, prefixes or attributes of folio.

use super::decision::starts_a_block;
use super::plain::LostChoice;
use crate::lookup::Found;
use crate::model::{Author, InstructionState, Message, Report, ReportOutcome, SuggestionStatus, Thread};

fn name(a: Author) -> &'static str {
    match a {
        Author::Person => "Person",
        Author::Agent => "Agent",
        Author::Daemon => "Daemon",
    }
}

fn state(s: InstructionState) -> &'static str {
    match s {
        InstructionState::Open => "open",
        InstructionState::Completed => "completed",
        InstructionState::NotPerformed => "not performed",
        InstructionState::Withdrawn => "withdrawn",
    }
}

fn status(s: SuggestionStatus) -> &'static str {
    match s {
        SuggestionStatus::Proposed => "open",
        SuggestionStatus::Accepted => "accepted",
        SuggestionStatus::Rejected => "rejected",
        SuggestionStatus::Stale => "out of date",
    }
}

/// `**who:** words`; words that start a list or code begin under it.
fn said(who: &str, words: &str) -> Vec<String> {
    let mut lines = words.trim_end().split('\n').map(str::to_string);
    let first = lines.next().unwrap_or_default();
    let mut out = vec![format!("**{who}:**")];
    if starts_a_block(&first) || first.starts_with([' ', '\t']) {
        out.push(String::new());
        out.push(first);
    } else if !first.is_empty() {
        out[0] = format!("{} {first}", out[0]);
    }
    out.extend(lines);
    out
}

fn report(r: &Report) -> Vec<String> {
    let came = match r.outcome {
        ReportOutcome::Completed => "completed",
        ReportOutcome::NotPerformed => "not performed",
    };
    said(&format!("Agent, report, {came}"), &r.text)
}

fn message(m: &Message) -> Vec<Vec<String>> {
    let who = name(m.author);
    let who = match m.instruction_state() {
        Some(s) => format!("{who}, instruction, {}", state(s)),
        None => who.to_string(),
    };
    let reports = m.activations.iter().filter_map(|a| a.report.as_ref()).map(report);
    let selected = m
        .selected
        .iter()
        .map(|s| quoted(&[s.text.split('\n').map(str::to_string).collect()]));
    selected
        .chain(std::iter::once(said(&who, &m.text)))
        .chain(reports)
        .collect()
}

/// `paragraphs` inside one quote.
fn quoted(paragraphs: &[Vec<String>]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, p) in paragraphs.iter().enumerate() {
        if i > 0 {
            out.push(">".to_string());
        }
        let line = |l: &String| {
            if l.is_empty() {
                ">".to_string()
            } else {
                format!("> {l}")
            }
        };
        out.extend(p.iter().map(line));
    }
    out
}

/// A thread. `found` tells why it is apart from the text, when it is.
pub fn thread(t: &Thread, found: &Found) -> Vec<String> {
    let mut notes = Vec::new();
    match found {
        Found::Ambiguous { count } => notes.push(format!("its words are there {count} times")),
        Found::Orphaned => notes.push("its words are gone".to_string()),
        _ => {}
    }
    if t.closed() {
        notes.push("closed".to_string());
    }
    let head = match notes.is_empty() {
        true => "**Discussion**".to_string(),
        false => format!("**Discussion** ({})", notes.join(", ")),
    };
    let mut all = vec![vec![head]];
    // Words of several blocks are said whole with the message.
    let whole = t.messages.first().is_some_and(|m| m.selected.is_some());
    if !t.anchor.quote.is_empty() && !whole {
        all.push(quoted(&[t.anchor.quote.split('\n').map(str::to_string).collect()]));
    }
    all.extend(t.messages.iter().flat_map(message));
    for s in &t.suggestions {
        all.push(said(&format!("Agent, suggestion, {}", status(s.status)), &s.text));
    }
    quoted(&all)
}

/// A decision whose list is gone, with the choice made then.
pub fn lost(l: &LostChoice) -> Vec<String> {
    let why = if l.ambiguous {
        "its list is there more than once"
    } else {
        "its list is gone"
    };
    let mut all = vec![vec![format!("**Decision** ({why})")]];
    if !l.question.is_empty() {
        all.push(l.question.split('\n').map(str::to_string).collect());
    }
    let mut list = Vec::new();
    for (i, o) in l.options.iter().enumerate() {
        let mark = if l.own.is_none() && l.chosen == Some(i) {
            "[x]"
        } else {
            "[ ]"
        };
        list.extend(super::decision::render_answer(&format!("- {mark} "), &o.text));
    }
    if let Some(own) = &l.own {
        list.extend(super::decision::render_answer("- [x] ", own));
    }
    all.push(list);
    quoted(&all)
}
