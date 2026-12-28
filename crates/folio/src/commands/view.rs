//! Reading commands: `show`, `check`, `result`, `pending`. They print no words of the
//! person's language: ids, versions and the document's own text.

use std::path::Path;

use folio_core::markdown::{LostChoice, Severity, parse};
use folio_core::{Author, Content, Document, InstructionState, Report, Resolution, Thread};
use serde_json::json;

use crate::host::events::{part_name, selected_words};

use crate::commands::ops::word;
use crate::host::{self, HostError, Result, annotations};

fn indent(text: &str, by: &str) -> String {
    text.lines().map(|l| format!("{by}{l}")).collect::<Vec<_>>().join("\n")
}

/// The lines of an option after its first one, under it.
fn under(text: &str) -> String {
    text.replace('\n', "\n      ")
}

fn who(a: Author) -> &'static str {
    match a {
        Author::Person => "q",
        Author::Agent => "a",
        Author::Daemon => "d",
    }
}

/// ` completed: words`, on a line of its own for each line of the words.
fn report(r: Option<&Report>) -> String {
    let words = |r: &Report| format!(" {}: {}", word(r.outcome), r.text.replace('\n', "\n        "));
    r.map(words).unwrap_or_default()
}

/// A thread with its messages, their ids and the suggestions.
fn thread(t: &Thread, out: &mut Vec<String>) {
    let state = if t.closed() { " closed" } else { "" };
    let quote = if t.anchor.is_whole_block() {
        String::new()
    } else {
        let part = t.anchor.part.as_ref();
        let part = part_name(part.map(|p| p.kind), part.and_then(|p| p.option.as_ref()));
        format!("{part} «{}»", t.anchor.quote)
    };
    out.push(format!("  {}{quote}{state}", t.id));
    for m in &t.messages {
        let re = m.in_reply_to.as_ref().map(|r| format!(" re={r}")).unwrap_or_default();
        let kind = m.kind.map(|k| format!(" {}", word(k))).unwrap_or_default();
        out.push(format!("    {} {}{re}{kind}:", who(m.author), m.id));
        if m.selected.is_some() {
            out.push(indent(selected_words(m.selected.as_ref()).trim_start(), "      "));
        }
        out.push(indent(&m.text, "      "));
        for (n, a) in (1u32..).zip(&m.activations) {
            out.push(format!("      {n} {}{}", word(a.state()), report(a.report.as_ref())));
        }
    }
    for sug in &t.suggestions {
        let status = serde_json::to_value(sug.status).unwrap_or_default();
        out.push(format!(
            "    s {} {} base={}:",
            sug.id,
            status.as_str().unwrap_or(""),
            sug.base
        ));
        out.push(indent(&sug.text, "      "));
    }
}

/// A decision whose list is gone, on one line: its options and the choice made then.
fn lost_choice(l: &LostChoice) -> String {
    let options: Vec<&str> = l.options.iter().map(|o| o.text.as_str()).collect();
    let choice = match (&l.own, l.chosen.and_then(|i| options.get(i))) {
        (Some(own), _) => own.as_str(),
        (None, Some(option)) => option,
        _ => "-",
    };
    let why = if l.ambiguous { "ambiguous" } else { "missing" };
    let line = |s: &str| s.replace('\n', " ");
    format!(
        "  decision {} {why} «{}» [{}]: {}",
        l.block,
        line(&l.question),
        line(&options.join(" | ")),
        line(choice)
    )
}

/// The document for a reader: blocks with their ids and versions, decisions with their
/// marks, threads with message ids (the id lines hidden), and what holds Done.
pub fn human(doc: &Document, s: &host::Snapshot) -> String {
    let mut out = Vec::new();
    let state = if doc.done() { "done" } else { "open" };
    out.push(format!("# {} [{state}]", doc.meta.title.as_deref().unwrap_or("")));
    if s.readiness.ready() {
        out.push("ready".into());
    } else {
        out.push(format!("holds: {}", s.readiness.describe()));
    }
    for b in &doc.blocks {
        let mut tags = vec![b.id.clone()];
        if b.rewrite {
            tags.push("rewrite".into());
        }
        if let Some(d) = b.content.decision() {
            tags.push("decision".into());
            if let Some(w) = d.waits {
                tags.push(format!(
                    "waits={}",
                    serde_json::to_value(w).unwrap_or_default().as_str().unwrap_or("")
                ));
            }
            if d.holds() {
                tags.push("holds".into());
            }
        }
        out.push(String::new());
        out.push(format!(
            "## {} [{}] v={}",
            b.heading.as_deref().unwrap_or(""),
            tags.join(" "),
            b.content_version()
        ));
        match &b.content {
            Content::Text { text } => out.push(text.clone()),
            Content::Decision(d) => {
                out.push(d.question.clone());
                for (i, o) in d.options.iter().enumerate() {
                    let mark = if d.chosen == Some(i) && d.own.is_none() {
                        "[x]"
                    } else {
                        "[ ]"
                    };
                    let rec = if d.recommended == Some(i) { " {rec}" } else { "" };
                    let id = o.id.as_ref().map(|id| format!(" #{id}")).unwrap_or_default();
                    out.push(format!("  {mark} {}) {}{rec}{id}", o.label, under(&o.text)));
                }
                if let Some(own) = &d.own {
                    out.push(format!("  [x] own: {}", under(own)));
                }
                if !d.reason.is_empty() {
                    out.push(d.reason.clone());
                }
            }
        }
        for t in doc.threads.iter().filter(|t| t.block() == b.id) {
            thread(t, &mut out);
        }
    }
    let gone: Vec<&Thread> = doc.threads.iter().filter(|t| doc.block(t.block()).is_none()).collect();
    let lost = s.parsed.lost_choices();
    if !gone.is_empty() || !lost.is_empty() {
        out.push(String::new());
        out.push("## not in the text any more".into());
        gone.into_iter().for_each(|t| thread(t, &mut out));
        out.extend(lost.iter().map(lost_choice));
    }
    out.join("\n")
}

pub fn show(file: &Path, json: bool) -> Result<i32> {
    let s = host::load(file)?;
    let doc = s.document();
    if json {
        let mut v = json!({
            "document": doc,
            "versions": s.versions,
            "readiness": s.readiness,
            "ready": s.readiness.ready(),
            "pending": host::events::pending(doc),
            "diagnostics": s.parsed.diagnostics,
        });
        if s.parsed.ordinary() {
            v["ordinary"] = json!({
                "annotations": annotations::path(file),
                "checklists": s.parsed.checklists(),
                "lost_choices": s.parsed.lost_choices(),
            });
        }
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    } else {
        println!("{}", human(doc, &s));
    }
    Ok(0)
}

/// `folio check`: `FILE:LINE: error[rule]: message`, errors exit 7.
pub fn check(file: &Path) -> Result<i32> {
    let src = std::fs::read_to_string(file).map_err(|_| HostError::Missing(file.to_path_buf()))?;
    let p = parse(&src);
    for d in &p.diagnostics {
        let level = if d.severity == Severity::Error {
            "error"
        } else {
            "warning"
        };
        println!("{}:{}: {level}[{}]: {}", file.display(), d.line, d.rule, d.message);
    }
    if !p.folio {
        eprintln!(
            "folio: {} is not a folio file (no `folio: 1` in its front matter)",
            file.display()
        );
        return Ok(6);
    }
    Ok(if p.has_errors() { 7 } else { 0 })
}

pub fn result(file: &Path, json: bool) -> Result<i32> {
    let doc = host::document(file)?;
    let out = doc.outcome();
    if json {
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
        return Ok(0);
    }
    println!("state: {}", if doc.done() { "done" } else { "open" });
    for d in &out.decisions {
        let choice = match &d.choice {
            folio_core::result::Choice::Option { label, .. } => format!("{label})"),
            folio_core::result::Choice::Own => "own:".into(),
            folio_core::result::Choice::None => "-".into(),
        };
        println!("decision {} {choice} {}", d.block, d.answer);
    }
    for s in &out.suggestions {
        println!("suggestion {} {} {}: {}", s.id, word(s.status), s.block, s.text);
    }
    for t in &out.open_threads {
        let part = part_name(
            t.part.as_ref().map(|p| p.kind),
            t.part.as_ref().and_then(|p| p.option.as_ref()),
        );
        let more = selected_words(t.selected.as_ref());
        println!("open {} {}{part} «{}»{more}: {}", t.id, t.block, t.quote, t.question);
    }
    // `remaining` starts every line of work the agent still has to do.
    for i in &out.instructions {
        let label = if i.remaining {
            "remaining instruction"
        } else {
            "instruction"
        };
        println!(
            "{label} {} {} {} {} «{}»{}: {}",
            i.message,
            i.activation,
            word(i.state),
            i.block,
            i.quote,
            selected_words(i.selected.as_ref()),
            i.text.replace('\n', "\n    ")
        );
        for h in &i.history {
            println!(
                "  before {} {}{}",
                h.activation,
                word(h.state),
                report(h.report.as_ref())
            );
        }
        if let Some(r) = &i.report {
            println!("  report{}", report(Some(r)));
        }
    }
    for i in &out.inherited {
        println!(
            "remaining inherited {} {} «{}»{}: {}",
            i.message,
            i.block,
            i.quote,
            selected_words(i.selected.as_ref()),
            i.text
        );
    }
    Ok(0)
}

pub fn pending(file: &Path, json: bool) -> Result<i32> {
    let list = host::pending(file)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&list).unwrap_or_default());
        return Ok(0);
    }
    for p in &list {
        let quote = match p.anchor {
            Resolution::WholeBlock => String::new(),
            _ => format!(" «{}»", p.quote),
        };
        let work = match (p.activation, p.state) {
            (Some(n), Some(InstructionState::Open)) => format!(" instruction {n} open"),
            _ => String::new(),
        };
        let part = part_name(p.part, p.option.as_ref());
        let quote = quote + &selected_words(p.selected.as_ref());
        println!("{}{work} in {}{part}{quote}: {}", p.message, p.block, p.text);
    }
    Ok(0)
}
