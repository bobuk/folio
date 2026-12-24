//! Writing a changed document over its source: every part that changed gets its lines
//! rewritten; every other byte stays.

use std::collections::BTreeSet;
use std::ops::Range;

use super::decision;
use super::front::{self, key_lines};
use super::render::{self, block_attrs, heading_line, text_body};
use super::threads::{first_attrs, message_attrs, suggestion_attrs};
use super::{BlockSpan, Parsed, Seg, ThreadSpan};
use crate::model::{Block, Content, Document, Thread, ThreadId};

struct Edit {
    start: usize,
    end: usize,
    text: String,
    order: usize,
}

struct Out<'a> {
    src: &'a str,
    eol: &'static str,
    edits: Vec<Edit>,
    /// Message spans rewritten or removed: they get no separate id line.
    touched: BTreeSet<usize>,
    /// Threads written new: once each.
    new_threads: BTreeSet<ThreadId>,
}

impl Out<'_> {
    fn push(&mut self, r: Range<usize>, text: String) {
        let order = self.edits.len();
        self.edits.push(Edit {
            start: r.start,
            end: r.end,
            text,
            order,
        });
    }

    fn join(&self, lines: &[String]) -> String {
        lines.join(self.eol)
    }

    /// Lines in place of `seg` (none: the lines go).
    fn replace(&mut self, seg: Seg, lines: &[String]) {
        let mut text = self.join(lines);
        if seg.eol && !lines.is_empty() {
            text.push_str(self.eol);
        }
        self.push(seg.range(), text);
    }

    /// Lines after the line that ends at `slot.end`, with a blank line before them when `blank`.
    fn insert(&mut self, slot: Seg, lines: &[String], blank: bool) {
        let mut text = String::new();
        if !slot.eol {
            text.push_str(self.eol);
        }
        if blank {
            text.push_str(self.eol);
        }
        text.push_str(&self.join(lines));
        if slot.eol {
            text.push_str(self.eol);
        }
        self.push(slot.end..slot.end, text);
    }

    fn finish(mut self) -> String {
        self.edits.sort_by_key(|e| (e.start, e.end > e.start, e.order));
        let mut out = String::with_capacity(self.src.len());
        let mut at = 0;
        for e in &self.edits {
            if e.start < at {
                debug_assert!(false, "overlapping edits at {}", e.start);
                continue;
            }
            out.push_str(&self.src[at..e.start]);
            out.push_str(&e.text);
            at = e.end;
        }
        out.push_str(&self.src[at..]);
        out
    }
}

/// Prints `new` over `p`. A file with errors (two blocks or threads with one id) prints
/// back as it is only unchanged: writes refuse such files.
pub fn print(p: &Parsed, new: &Document, all_ids: bool) -> String {
    if *new == p.doc && !all_ids {
        return p.src.clone();
    }
    let (old, map) = (&p.doc, &p.map);
    let mut out = Out {
        src: &p.src,
        eol: map.eol,
        edits: Vec::new(),
        touched: BTreeSet::new(),
        new_threads: BTreeSet::new(),
    };
    front_matter(p, new, &mut out);
    if old.preamble != new.preamble {
        let lines = text_body(&new.preamble);
        match map.preamble {
            Some(seg) => out.replace(seg, &lines),
            None => out.insert(
                map.first_slot,
                &lines,
                map.first_slot.start != map.body_start || map.front.is_some(),
            ),
        }
    }
    // Each new block takes the first old block with its id that is not taken yet.
    let mut taken = vec![false; map.blocks.len()];
    let pairs: Vec<Option<usize>> = new
        .blocks
        .iter()
        .map(|nb| {
            let i = map
                .blocks
                .iter()
                .enumerate()
                .position(|(i, s)| !taken[i] && s.id == nb.id)?;
            taken[i] = true;
            Some(i)
        })
        .collect();
    for (i, span) in map.blocks.iter().enumerate() {
        if !taken[i] {
            out.push(span.range.clone(), String::new());
            continue;
        }
        for ts in &span.threads {
            let kept = new.thread(&ts.id).is_some_and(|t| t.block() == span.id);
            if !kept {
                remove_thread(&mut out, ts);
            }
        }
    }
    let mut slot = map.first_slot;
    let mut level = map.blocks.first().map_or(2, |b| b.level);
    let at_start = map.front.is_none() && map.preamble.is_none();
    for (nb, pair) in new.blocks.iter().zip(pairs) {
        let threads: Vec<&Thread> = new.threads.iter().filter(|t| t.block() == nb.id).collect();
        match pair {
            Some(i) => {
                let span = &map.blocks[i];
                edit_block(&mut out, p, &old.blocks[i], nb, span, &threads);
                slot = span.content_end;
                level = span.level;
            }
            None => {
                let lines = render::block(nb, level, &threads);
                if at_start && slot.start == map.body_start {
                    let mut text = out.join(&lines);
                    text.push_str(out.eol);
                    if slot.start < p.src.len() {
                        text.push_str(out.eol);
                    }
                    out.push(slot.start..slot.start, text);
                } else {
                    out.insert(slot, &lines, true);
                }
            }
        }
    }
    if all_ids || !out.edits.is_empty() {
        write_ids(&mut out, p, new);
    }
    out.finish()
}

fn front_matter(p: &Parsed, new: &Document, out: &mut Out) {
    let old = &p.doc;
    let Some(f) = &p.map.front else {
        if old.meta != new.meta || old.tldr != new.tldr {
            let mut lines = front::render(&new.meta, &new.tldr);
            lines.push(String::new());
            let mut text = out.join(&lines);
            text.push_str(out.eol);
            out.push(p.map.body_start..p.map.body_start, text);
        }
        return;
    };
    for key in front::KEYS {
        let (was, now) = (
            key_lines(key, &old.meta, &old.tldr),
            key_lines(key, &new.meta, &new.tldr),
        );
        if was == now {
            continue;
        }
        let now = now.unwrap_or_default();
        match f.keys.iter().find(|(k, _)| k == key) {
            Some((_, r)) => {
                let eol = p.src[..r.end].ends_with('\n');
                out.replace(
                    Seg {
                        start: r.start,
                        end: r.end,
                        eol,
                    },
                    &now,
                );
            }
            None if !now.is_empty() => {
                let mut text = out.join(&now);
                text.push_str(out.eol);
                out.push(f.close..f.close, text);
            }
            None => {}
        }
    }
}

/// What a block's heading attributes hold.
fn head(b: &Block) -> impl PartialEq + '_ {
    let d = b
        .content
        .decision()
        .map(|d| (d.waits, d.decided_by, d.confirmed_at, d.product, d.answered()));
    (b.section, &b.attrs, b.author, &b.depends_on, b.rewrite, d)
}

fn edit_block(out: &mut Out, p: &Parsed, ob: &Block, nb: &Block, span: &BlockSpan, threads: &[&Thread]) {
    if ob.heading != nb.heading || head(ob) != head(nb) {
        let attrs = block_attrs(nb, Some(&span.attrs));
        if ob.heading != nb.heading {
            out.push(
                span.heading.clone(),
                heading_line(span.level, nb.heading.as_deref(), &attrs),
            );
        } else {
            out.push(span.brace.clone(), attrs.render());
        }
    }
    if ob.content != nb.content {
        let partial = match (&ob.content, &nb.content, &span.decision) {
            (Content::Decision(a), Content::Decision(b), Some(ds)) => edit_decision(out, a, b, ds),
            _ => false,
        };
        if !partial {
            let lines = render::body(&nb.content);
            match span.body.split_first() {
                Some((first, rest)) => {
                    out.replace(*first, &lines);
                    for s in rest {
                        out.replace(*s, &[]);
                    }
                }
                None if !lines.is_empty() => out.insert(span.head, &lines, true),
                None => {}
            }
        }
    }
    for t in threads {
        match span.threads.iter().find(|s| s.id == t.id) {
            Some(ts) => edit_thread(out, p, t, ts),
            None => {
                let elsewhere = p
                    .map
                    .blocks
                    .iter()
                    .any(|b| b.id == nb.id && b.threads.iter().any(|s| s.id == t.id));
                if !elsewhere && out.new_threads.insert(t.id.clone()) {
                    out.insert(span.content_end, &render::thread(t), true);
                }
            }
        }
    }
}

/// Rewrites only the decision's parts that changed; false when it cannot.
fn edit_decision(
    out: &mut Out,
    a: &crate::model::Decision,
    b: &crate::model::Decision,
    ds: &super::DecisionSpan,
) -> bool {
    let n = b.options.len();
    if a.options.len() != n || ds.items.len() != n || n == 0 {
        return false;
    }
    if a.question != b.question && (ds.question.is_none() || b.question.is_empty()) {
        return false;
    }
    if a.question != b.question
        && let Some(q) = ds.question
    {
        out.replace(q, &decision::render_question(b));
    }
    // A source an older folio wrote may mark an option beside the own answer: a new choice
    // takes that mark away too, any other change leaves the line.
    let chose = (a.chosen, &a.own) != (b.chosen, &b.own);
    for (i, item) in ds.items.iter().enumerate() {
        let now = decision::render_option(b, i);
        let mark_differs = ds.checked.get(i) != Some(&decision::marked(b, i));
        if decision::render_option(a, i) != now || (chose && mark_differs) {
            out.replace(*item, &now);
        }
    }
    if a.own != b.own {
        match ds.own {
            Some(s) => out.replace(s, &decision::render_own(b)),
            None => out.insert(ds.list_end, &decision::render_own(b), false),
        }
    }
    if a.reason != b.reason {
        let lines = decision::render_reason(b);
        match ds.reason {
            Some(s) => out.replace(s, &lines),
            None => out.insert(ds.list_end, &lines, true),
        }
    }
    true
}

fn remove_thread(out: &mut Out, ts: &ThreadSpan) {
    for m in &ts.messages {
        out.touched.insert(m.lines.start);
        out.replace(m.lines, &[]);
    }
    for s in &ts.suggestions {
        out.replace(s.lines, &[]);
    }
}

fn edit_thread(out: &mut Out, p: &Parsed, t: &Thread, ts: &ThreadSpan) {
    let old = p.doc.thread(&t.id);
    for ms in &ts.messages {
        let was = old.and_then(|o| o.message(&ms.id));
        match t.message(&ms.id) {
            None => {
                out.touched.insert(ms.lines.start);
                out.replace(ms.lines, &[]);
            }
            Some(m) if was != Some(m) => {
                out.touched.insert(ms.lines.start);
                match &ms.id_line {
                    // Its kind or its work changed, not its words: only the id line is new.
                    Some((r, base)) if was.is_some_and(|w| w.text == m.text) => {
                        let now = message_attrs(t, m, Some(base));
                        out.push(r.clone(), format!("{} {}", ms.prefix, now.render()));
                    }
                    id_line => {
                        let base = id_line.as_ref().map(|(_, a)| a);
                        out.replace(ms.lines, &render::message(t, m, base));
                    }
                }
            }
            Some(_) if ms.id.n == 1 => {
                if let Some((r, base)) = &ms.id_line {
                    let now = first_attrs(t, Some(base));
                    if now.render() != base.render() {
                        out.push(r.clone(), format!("{} {}", ms.prefix, now.render()));
                    }
                }
            }
            Some(_) => {}
        }
    }
    for ss in &ts.suggestions {
        let was = old.and_then(|o| o.suggestions.iter().find(|s| s.id == ss.id));
        match t.suggestions.iter().find(|s| s.id == ss.id) {
            None => out.replace(ss.lines, &[]),
            Some(s) if was.map(|w| &w.text) != Some(&s.text) => out.replace(ss.lines, &render::suggestion(s)),
            Some(s) => {
                let (r, base) = &ss.id_line;
                let now = suggestion_attrs(s, Some(base));
                if now.render() != base.render() {
                    out.push(r.clone(), format!("s> {}", now.render()));
                }
            }
        }
    }
    let mut added: Vec<String> = Vec::new();
    for m in &t.messages {
        if !ts.messages.iter().any(|s| s.id == m.id) {
            added.extend(render::message(t, m, None));
        }
    }
    for s in &t.suggestions {
        if !ts.suggestions.iter().any(|x| x.id == s.id) {
            added.extend(render::suggestion(s));
        }
    }
    if !added.is_empty() {
        out.insert(ts.last, &added, false);
    }
}

/// Id lines for messages that have none in the file.
fn write_ids(out: &mut Out, p: &Parsed, new: &Document) {
    for span in &p.map.blocks {
        for ts in &span.threads {
            let Some(t) = new.thread(&ts.id) else { continue };
            for ms in &ts.messages {
                if ms.id_line.is_some() || out.touched.contains(&ms.lines.start) {
                    continue;
                }
                let Some(m) = t.message(&ms.id) else { continue };
                let attrs = message_attrs(t, m, None);
                let text = format!("{} {}{}", ms.prefix, attrs.render(), out.eol);
                out.push(ms.lines.start..ms.lines.start, text);
            }
        }
    }
}
