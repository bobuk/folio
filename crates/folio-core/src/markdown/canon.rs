//! What a file holds of a document: the canonical form both sides of a write are compared
//! in. The file keeps no revision (a host counts it), no `seen` (the window keeps it) and not
//! the option an own answer replaced (one `[x]`, at the answer); a kind, an instruction and
//! selected words are only on the person's messages; threads come in file order; text has no blank lines around it
//! and no `\r`.

use crate::model::{Author, Block, Content, Document};

fn trim_blank_lines(s: &str) -> String {
    let s = s.replace("\r\n", "\n");
    let lines: Vec<&str> = s.split('\n').collect();
    let first = lines.iter().position(|l| !l.trim().is_empty());
    let last = lines.iter().rposition(|l| !l.trim().is_empty());
    match (first, last) {
        (Some(a), Some(b)) => lines[a..=b].join("\n"),
        _ => String::new(),
    }
}

fn block(b: &mut Block) {
    b.seen = true;
    match &mut b.content {
        Content::Text { text } => *text = trim_blank_lines(text),
        Content::Decision(d) => {
            d.question = trim_blank_lines(&d.question);
            d.reason = trim_blank_lines(&d.reason);
            if let Some(own) = &mut d.own {
                *own = own.trim().to_string();
            }
            for o in &mut d.options {
                o.text = o.text.trim().to_string();
                o.label = o.label.trim().to_string();
            }
            if d.decided_by != Author::Person {
                d.confirmed_at = None;
            }
            if d.own.is_some() {
                d.chosen = None;
            }
        }
    }
    if b.heading.as_deref().is_some_and(|h| h.trim().is_empty()) {
        b.heading = None;
    }
}

/// The document as a file holds it.
pub fn canonical(doc: &Document) -> Document {
    let mut d = doc.clone();
    d.revision = 0;
    d.preamble = trim_blank_lines(&d.preamble);
    d.blocks.iter_mut().for_each(block);
    let order: Vec<&str> = doc.blocks.iter().map(|b| b.id.as_str()).collect();
    let place = |id: &str| order.iter().position(|b| *b == id).unwrap_or(usize::MAX);
    d.threads
        .sort_by(|a, b| place(a.block()).cmp(&place(b.block())).then_with(|| a.id.cmp(&b.id)));
    for t in &mut d.threads {
        if t.anchor.is_whole_block() {
            t.anchor.start = 0;
            t.anchor.end = 0;
            t.anchor.prefix.clear();
            t.anchor.suffix.clear();
        } else {
            t.anchor.end = t.anchor.start + t.anchor.quote.chars().count();
        }
        for m in t.messages.iter_mut().filter(|m| m.author != Author::Person) {
            m.kind = None;
            m.activations.clear();
            m.selected = None;
        }
        t.suggestions.sort_by(|a, b| a.id.cmp(&b.id));
    }
    d
}

/// Where two canonical documents differ first, in words.
pub fn first_difference(want: &Document, got: &Document) -> String {
    if want.meta != got.meta || want.tldr != got.tldr {
        return "the front matter".into();
    }
    if want.preamble != got.preamble {
        return "the text before the first block".into();
    }
    let ids = |d: &Document| d.blocks.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
    if ids(want) != ids(got) {
        return format!("the blocks would read as {:?}, not {:?}", ids(got), ids(want));
    }
    if let Some((w, _)) = want.blocks.iter().zip(&got.blocks).find(|(w, g)| w != g) {
        return format!("block {} would read back differently", w.id);
    }
    let tids = |d: &Document| d.threads.iter().map(|t| t.id.to_string()).collect::<Vec<_>>();
    if tids(want) != tids(got) {
        return format!("the threads would read as {:?}, not {:?}", tids(got), tids(want));
    }
    match want.threads.iter().zip(&got.threads).find(|(w, g)| w != g) {
        Some((w, _)) => format!("thread {} would read back differently", w.id),
        None => "the document".into(),
    }
}
