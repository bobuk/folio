//! The lines folio writes for a part of the document. A block heading carries its state in
//! attributes: the section and `.decision`, `.product`, `.rewrite` as classes, `waits=`,
//! `by=person@<version>` or `by=agent`, `depends_on=a,b`, `author=person` (an agent's block
//! needs none). No words of a language: the window names states in the person's language.

use super::ThreadSpan;
use super::attrs::{AttrList, Tok};
use super::decision;
use super::front;
use super::threads::{message_attrs, prefix, suggestion_attrs, text_lines};
use crate::model::{Author, Block, Content, Document, Message, Section, Suggestion, Thread, WaitReason};

/// Classes and keys folio reads; the rest are the block's own attributes.
pub const SECTION_CLASSES: [&str; 5] = ["goal", "what", "bounds", "check", "finding_out"];
pub const FLAG_CLASSES: [&str; 3] = ["decision", "product", "rewrite"];
pub const KEYS: [&str; 4] = ["waits", "by", "depends_on", "author"];

pub fn section_class(s: Section) -> &'static str {
    match s {
        Section::Goal => "goal",
        Section::What => "what",
        Section::Bounds => "bounds",
        Section::Check => "check",
        Section::FindingOut => "finding_out",
    }
}

pub fn section_of(class: &str) -> Option<Section> {
    Some(match class {
        "goal" => Section::Goal,
        "what" => Section::What,
        "bounds" => Section::Bounds,
        "check" => Section::Check,
        "finding_out" => Section::FindingOut,
        _ => return None,
    })
}

pub fn waits_name(w: WaitReason) -> &'static str {
    match w {
        WaitReason::Irreversible => "irreversible",
        WaitReason::Scope => "scope",
        WaitReason::NoRecommendation => "norec",
    }
}

pub fn author_name(a: Author) -> &'static str {
    match a {
        Author::Person => "person",
        Author::Agent => "agent",
        Author::Daemon => "daemon",
    }
}

/// The heading attributes of `b`, on top of the ones written.
pub fn block_attrs(b: &Block, base: Option<&AttrList>) -> AttrList {
    let mut a = base.cloned().unwrap_or_else(|| AttrList::new(&b.id));
    let known_class = |c: &str| SECTION_CLASSES.contains(&c) || FLAG_CLASSES.contains(&c);
    a.retain(|t| match t {
        Tok::Class(c) => known_class(c) || b.attrs.classes.contains(c),
        Tok::Pair(k, _) => KEYS.contains(&k.as_str()) || b.attrs.pairs.contains_key(k),
        _ => true,
    });
    for c in SECTION_CLASSES {
        a.set_class(c, b.section.map(section_class) == Some(c));
    }
    let d = b.content.decision();
    a.set_class("decision", d.is_some());
    a.set_class("product", d.is_some_and(|d| d.product));
    a.set_class("rewrite", b.rewrite);
    for c in &b.attrs.classes {
        a.set_class(c, true);
    }
    for (k, v) in &b.attrs.pairs {
        a.set_pair(k, Some(v));
    }
    a.set_pair("waits", d.and_then(|d| d.waits).map(waits_name));
    let by = d.and_then(|d| match (d.decided_by, d.confirmed_at) {
        (Author::Person, Some(v)) => Some(format!("person@{v}")),
        (Author::Agent, _) if !d.answered() => None,
        (who, _) => Some(author_name(who).to_string()),
    });
    a.set_pair("by", by.as_deref());
    let deps = (!b.depends_on.is_empty()).then(|| b.depends_on.join(","));
    a.set_pair("depends_on", deps.as_deref());
    a.set_pair("author", (b.author != Author::Agent).then(|| author_name(b.author)));
    a
}

/// A heading line.
pub fn heading_line(level: usize, heading: Option<&str>, attrs: &AttrList) -> String {
    let hashes = "#".repeat(level.clamp(1, 6));
    match heading.filter(|h| !h.is_empty()) {
        Some(h) => format!("{hashes} {h} {}", attrs.render()),
        None => format!("{hashes} {}", attrs.render()),
    }
}

/// Lines of block text; a line that would read as a thread line gets a `\`.
pub fn text_body(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let code = super::lines::Shape::of(text, 0);
    let mut at = 0;
    text.split('\n')
        .map(|l| {
            let start = at;
            at += l.len() + 1;
            if !code.in_code(start) && prefix(l.trim_start_matches('\\')).is_some() {
                format!("\\{l}")
            } else {
                l.to_string()
            }
        })
        .collect()
}

pub fn body(c: &Content) -> Vec<String> {
    match c {
        Content::Text { text } => text_body(text),
        Content::Decision(d) => decision::render(d),
    }
}

fn message_prefix(m: &Message) -> &'static str {
    if m.author == Author::Person { "q>" } else { "a>" }
}

/// A message: its id line, over the attributes it has in the file (`base`), and its text.
pub fn message(t: &Thread, m: &Message, base: Option<&AttrList>) -> Vec<String> {
    let p = message_prefix(m);
    let mut out = vec![format!("{p} {}", message_attrs(t, m, base).render())];
    out.extend(text_lines(p, &m.text));
    out
}

/// A suggestion, over the attributes it has in the file (`base`).
pub fn suggestion(s: &Suggestion, base: Option<&AttrList>) -> Vec<String> {
    let mut out = vec![format!("s> {}", suggestion_attrs(s, base).render())];
    out.extend(text_lines("s>", &s.text));
    out
}

/// A whole thread: its messages, then its suggestions. `was`: where the file has it now, so the
/// attributes folio does not know go with it.
pub fn thread(t: &Thread, was: Option<&ThreadSpan>) -> Vec<String> {
    let mut out = Vec::new();
    for m in &t.messages {
        let span = was.and_then(|w| w.messages.iter().find(|s| s.id == m.id));
        let base = span.and_then(|s| s.id_line.as_ref()).map(|(_, a)| a);
        out.extend(message(t, m, base));
    }
    for s in &t.suggestions {
        let span = was.and_then(|w| w.suggestions.iter().find(|x| x.id == s.id));
        out.extend(suggestion(s, span.map(|x| &x.id_line.1)));
    }
    out
}

/// A whole block with its threads, blank lines between the parts.
pub fn block(b: &Block, level: usize, threads: &[&Thread]) -> Vec<String> {
    let mut out = vec![heading_line(level, b.heading.as_deref(), &block_attrs(b, None))];
    let text = body(&b.content);
    if !text.is_empty() {
        out.push(String::new());
        out.extend(text);
    }
    for t in threads {
        out.push(String::new());
        out.extend(thread(t, None));
    }
    out
}

/// A new file: front matter, preamble, blocks.
pub fn new_file(doc: &Document) -> String {
    let mut lines = front::render(&doc.meta, &doc.tldr);
    if !doc.preamble.is_empty() {
        lines.push(String::new());
        lines.extend(text_body(&doc.preamble));
    }
    for b in &doc.blocks {
        let threads: Vec<&Thread> = doc.threads.iter().filter(|t| t.block() == b.id).collect();
        lines.push(String::new());
        lines.extend(block(b, 2, &threads));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}
