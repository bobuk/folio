//! Reading commands: `show`, `check`, `result`, `pending`. They print no words of the
//! person's language: ids, versions and the document's own text.

use std::path::Path;

use folio_core::markdown::{Severity, parse};
use folio_core::{Author, Content, Document, Resolution};
use serde_json::json;

use crate::host::{self, HostError, Result};

fn indent(text: &str, by: &str) -> String {
    text.lines().map(|l| format!("{by}{l}")).collect::<Vec<_>>().join("\n")
}

fn who(a: Author) -> &'static str {
    match a {
        Author::Person => "q",
        Author::Agent => "a",
        Author::Daemon => "d",
    }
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
                    out.push(format!("  {mark} {}) {}{rec}", o.label, o.text));
                }
                if let Some(own) = &d.own {
                    out.push(format!("  [x] own: {own}"));
                }
                if !d.reason.is_empty() {
                    out.push(d.reason.clone());
                }
            }
        }
        for t in doc.threads.iter().filter(|t| t.block() == b.id) {
            let state = if t.closed() { " closed" } else { "" };
            let quote = if t.anchor.is_whole_block() {
                String::new()
            } else {
                format!(" «{}»", t.anchor.quote)
            };
            out.push(format!("  {}{quote}{state}", t.id));
            for m in &t.messages {
                let re = m.in_reply_to.as_ref().map(|r| format!(" re={r}")).unwrap_or_default();
                out.push(format!("    {} {}{re}:", who(m.author), m.id));
                out.push(indent(&m.text, "      "));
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
    }
    out.join("\n")
}

pub fn show(file: &Path, json: bool) -> Result<i32> {
    let s = host::load(file)?;
    let doc = s.document();
    if json {
        let v = json!({
            "document": doc,
            "versions": s.versions,
            "readiness": s.readiness,
            "ready": s.readiness.ready(),
            "pending": host::events::pending(doc),
            "diagnostics": s.parsed.diagnostics,
        });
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
    let doc = host::read(file)?.doc;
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
        let status = serde_json::to_value(s.status).unwrap_or_default();
        println!(
            "suggestion {} {} {}: {}",
            s.id,
            status.as_str().unwrap_or(""),
            s.block,
            s.text
        );
    }
    for t in &out.open_threads {
        println!("open {} {} «{}»: {}", t.id, t.block, t.quote, t.question);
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
        println!("{} in {}{quote}: {}", p.message, p.block, p.text);
    }
    Ok(0)
}
