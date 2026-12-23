//! Reading a file into a document and its spans.

use std::collections::BTreeMap;

use super::attrs::{AttrList, trailing};
use super::decision::{self, BodyLine};
use super::lines::{self, Line, Shape};
use super::render::{FLAG_CLASSES, KEYS, SECTION_CLASSES, section_of};
use super::threads::{Threads, prefix};
use super::{BlockSpan, DecisionSpan, Diagnostic, Parsed, Seg, Severity, SpanMap, anchor, front};
use crate::model::{Attrs, Author, Block, Content, ContentVersion, Document, Resolution, Section, Thread, WaitReason};

struct Reader<'a> {
    src: &'a str,
    lines: Vec<Line>,
    shape: Shape,
    problems: Vec<(usize, Severity, &'static str, String)>,
}

/// A block heading found by Markdown.
struct Start {
    line: usize,
    count: usize,
    level: usize,
    attrs: AttrList,
    brace: usize,
}

fn seg_of(lines: &[Line]) -> Option<Seg> {
    Some(Seg {
        start: lines.first()?.start,
        end: lines.last()?.next,
        eol: lines.last()?.has_eol(),
    })
}

impl<'a> Reader<'a> {
    fn problem(&mut self, at: usize, severity: Severity, rule: &'static str, message: impl Into<String>) {
        self.problems.push((at, severity, rule, message.into()));
    }

    fn text(&self, l: &Line) -> &'a str {
        l.text(self.src)
    }

    /// A body line's text with a `\` before a thread prefix taken off.
    fn unescaped(&self, l: &Line) -> &'a str {
        let t = self.text(l);
        if !self.shape.in_code(l.start) && t.starts_with('\\') && prefix(t.trim_start_matches('\\')).is_some() {
            &t[1..]
        } else {
            t
        }
    }

    fn is_thread(&self, l: &Line) -> bool {
        !self.shape.in_code(l.start) && prefix(self.text(l)).is_some()
    }

    /// The lines without blank ones around them.
    fn trim<'l>(&self, lines: &'l [Line]) -> &'l [Line] {
        let first = lines.iter().position(|l| !l.blank(self.src)).unwrap_or(lines.len());
        let last = lines.iter().rposition(|l| !l.blank(self.src)).map_or(first, |i| i + 1);
        &lines[first..last.max(first)]
    }

    fn joined(&self, lines: &[Line]) -> String {
        lines.iter().map(|l| self.unescaped(l)).collect::<Vec<_>>().join("\n")
    }

    fn starts(&self, from: usize) -> (Vec<Start>, Vec<usize>) {
        let mut starts = Vec::new();
        let mut plain = Vec::new();
        for h in &self.shape.headings {
            let line = self.lines.partition_point(|l| l.start < h.range.start);
            if line < from || line >= self.lines.len() {
                continue;
            }
            let count = self.lines[line..]
                .iter()
                .take_while(|l| l.start < h.range.end)
                .count()
                .max(1);
            match trailing(self.text(&self.lines[line])) {
                Some((attrs, brace)) if attrs.id().is_some() => starts.push(Start {
                    line,
                    count,
                    level: h.level,
                    attrs,
                    brace,
                }),
                _ => plain.push(line),
            }
        }
        (starts, plain)
    }
}

/// Reads `src`. See the module docs of `markdown`.
pub fn parse(src: &str) -> Parsed {
    let bom = if src.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let all = lines::split(src, bom);
    let found = front::find(src, &all);
    let body_line = found.as_ref().map_or(0, |(_, n)| *n);
    let body_start = match &found {
        Some((f, _)) => f.range.end,
        None => bom,
    };
    let mut r = Reader {
        src,
        shape: Shape::of(src, body_start),
        lines: all,
        problems: Vec::new(),
    };
    let mut doc = Document::default();
    let mut folio = false;
    if let Some((f, _)) = &found {
        let read = front::read(&src[r.lines[0].next..f.close]);
        for e in &read.errors {
            r.problem(f.range.start, Severity::Error, "front", e.clone());
        }
        match &read.folio {
            Some(v) if v.as_u64() == Some(1) => folio = true,
            Some(v) => r.problem(
                f.range.start,
                Severity::Error,
                "front.folio",
                format!("folio: {v} is not a version this folio reads"),
            ),
            None => {}
        }
        doc.meta = read.meta;
        doc.tldr = read.tldr;
    }
    let (starts, plain) = r.starts(body_line);
    let first_block = starts.first().map_or(r.lines.len(), |s| s.line);
    let pre = r.trim(&r.lines[body_line..first_block]).to_vec();
    let stray: Vec<usize> = pre.iter().filter(|l| r.is_thread(l)).map(|l| l.start).collect();
    for at in stray {
        r.problem(
            at,
            Severity::Warning,
            "thread.place",
            "thread lines before the first block are text",
        );
    }
    doc.preamble = r.joined(&pre);
    let preamble = seg_of(&pre);
    let first_slot = preamble.map_or(
        Seg {
            start: body_start,
            end: body_start,
            eol: body_start == bom || r.src[..body_start].ends_with('\n'),
        },
        |p| Seg {
            start: p.end,
            end: p.end,
            eol: p.eol,
        },
    );
    let mut threads = Threads::default();
    let mut spans = Vec::new();
    for (i, s) in starts.iter().enumerate() {
        let end = starts.get(i + 1).map_or(r.lines.len(), |n| n.line);
        let (block, span) = read_block(&mut r, s, end, &mut threads);
        if doc.blocks.iter().any(|b| b.id == block.id) {
            r.problem(
                span.heading.start,
                Severity::Error,
                "block.duplicate",
                format!("block {} is there twice", block.id),
            );
        }
        doc.blocks.push(block);
        spans.push(span);
    }
    let (list, thread_spans, problems) = threads.finish();
    r.problems.extend(problems);
    for (block, ts) in thread_spans {
        if let Some(b) = spans.iter_mut().find(|b| b.id == block) {
            b.threads.push(ts);
        }
    }
    doc.threads = list;
    check_threads(&mut r, &doc, &spans);
    let plain_headings = plain
        .iter()
        .map(|&line| {
            let l = r.lines[line];
            let block = starts
                .iter()
                .rposition(|s| s.line < line)
                .map(|i| doc.blocks[i].id.clone());
            (l.start..l.end, block)
        })
        .collect();
    let line_table = r.lines.clone();
    let mut diagnostics: Vec<Diagnostic> = r
        .problems
        .into_iter()
        .map(|(at, severity, rule, message)| Diagnostic {
            line: lines::line_number(&line_table, at),
            severity,
            rule,
            message,
        })
        .collect();
    diagnostics.sort_by_key(|d| d.line);
    Parsed {
        src: src.to_string(),
        doc,
        diagnostics,
        folio,
        map: SpanMap {
            eol: lines::eol(src),
            body_start,
            front: found.map(|(f, _)| f),
            preamble,
            first_slot,
            blocks: spans,
            plain_headings,
        },
    }
}

fn read_block(r: &mut Reader, s: &Start, end: usize, threads: &mut Threads) -> (Block, BlockSpan) {
    let src = r.src;
    let first = r.lines[s.line];
    let head_lines = &r.lines[s.line..s.line + s.count];
    let last_head = head_lines[head_lines.len() - 1];
    let text = first.text(src);
    let heading_text = text[..s.brace].trim_end();
    let words = if heading_text.starts_with('#') {
        heading_text.trim_start_matches('#').trim()
    } else {
        heading_text.trim()
    };
    let id = s.attrs.id().unwrap_or_default().to_string();
    let body_lines: Vec<Line> = r.lines[s.line + s.count..end].to_vec();
    threads.end_run();
    let mut segments: Vec<Vec<Line>> = vec![Vec::new()];
    for l in &body_lines {
        if r.is_thread(l) {
            threads.line(src, &id, l);
            segments.push(Vec::new());
        } else {
            threads.end_run();
            segments.last_mut().expect("one").push(*l);
        }
    }
    threads.end_run();
    let pieces: Vec<Vec<Line>> = segments
        .iter()
        .map(|s| r.trim(s).to_vec())
        .filter(|s| !s.is_empty())
        .collect();
    let body: Vec<Seg> = pieces.iter().filter_map(|p| seg_of(p)).collect();
    let content_end = body_lines
        .iter()
        .rev()
        .find(|l| !l.blank(src))
        .copied()
        .unwrap_or(last_head);
    let (block, decision) = meaning(r, s, &id, words, &pieces);
    let span = BlockSpan {
        id,
        range: first.start..r.lines.get(end).map_or(src.len(), |l| l.start),
        level: s.level,
        heading: first.start..last_head.end,
        brace: first.start + s.brace..first.start + text.trim_end().len(),
        attrs: s.attrs.clone(),
        head: Seg {
            start: first.start,
            end: last_head.next,
            eol: last_head.has_eol(),
        },
        body,
        decision,
        threads: Vec::new(),
        content_end: Seg {
            start: content_end.next,
            end: content_end.next,
            eol: content_end.has_eol(),
        },
    };
    (block, span)
}

/// The block's attributes and content.
fn meaning(r: &mut Reader, s: &Start, id: &str, words: &str, pieces: &[Vec<Line>]) -> (Block, Option<DecisionSpan>) {
    let at = r.lines[s.line].start;
    let a = &s.attrs;
    let mut section: Option<Section> = None;
    let mut attrs = Attrs::default();
    for c in a.classes() {
        if let Some(sec) = section_of(c) {
            if section.is_some() {
                r.problem(
                    at,
                    Severity::Error,
                    "attr.section",
                    format!("block {id} has two sections"),
                );
            }
            section = Some(sec);
        } else if !SECTION_CLASSES.contains(&c) && !FLAG_CLASSES.contains(&c) {
            attrs.classes.push(c.to_string());
        }
    }
    let mut pairs = BTreeMap::new();
    for (k, v) in a.pairs() {
        if !KEYS.contains(&k) {
            pairs.insert(k.to_string(), v.to_string());
        }
    }
    attrs.pairs = pairs;
    let author = match a.pair("author") {
        None | Some("agent") => Author::Agent,
        Some("person") => Author::Person,
        Some("daemon") => Author::Daemon,
        Some(other) => {
            r.problem(
                at,
                Severity::Error,
                "attr.author",
                format!("author={other} is not person, agent or daemon"),
            );
            Author::Agent
        }
    };
    let depends_on = a
        .pair("depends_on")
        .map(|d| {
            d.split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut decision_span = None;
    let content = if a.has_class("decision") {
        let mut body: Vec<(BodyLine, Option<Line>)> = Vec::new();
        for (i, p) in pieces.iter().enumerate() {
            if i > 0 {
                body.push((BodyLine { text: "", code: false }, None));
            }
            for l in p {
                body.push((
                    BodyLine {
                        text: r.unescaped(l),
                        code: r.shape.in_code(l.start),
                    },
                    Some(*l),
                ));
            }
        }
        let lines: Vec<BodyLine> = body
            .iter()
            .map(|(b, _)| BodyLine {
                text: b.text,
                code: b.code,
            })
            .collect();
        let (mut d, layout, problems) = decision::parse(&lines);
        for (i, m) in problems {
            let at = body.get(i).and_then(|(_, l)| *l).map_or(at, |l| l.start);
            r.problem(at, Severity::Error, "decision", m);
        }
        if pieces.len() <= 1 {
            let file = |(a, b): (usize, usize)| {
                let (Some(x), Some(y)) = (body[a].1, body[b].1) else {
                    return Seg::default();
                };
                Seg {
                    start: x.start,
                    end: y.next,
                    eol: y.has_eol(),
                }
            };
            let items: Vec<Seg> = layout.items.iter().map(|&x| file(x)).collect();
            let last = layout.items.iter().chain(layout.own.iter()).map(|x| x.1).max();
            let list_end = last
                .map(|i| file((i, i)))
                .map(|s| Seg { start: s.end, ..s })
                .unwrap_or_default();
            decision_span = Some(DecisionSpan {
                question: layout.question.map(file),
                list_end,
                items,
                checked: layout.checked,
                own: layout.own.map(file),
                reason: layout.reason.map(file),
            });
        }
        d.product = a.has_class("product");
        d.waits = match a.pair("waits") {
            None => None,
            Some("irreversible") => Some(WaitReason::Irreversible),
            Some("scope") => Some(WaitReason::Scope),
            Some("norec") => Some(WaitReason::NoRecommendation),
            Some(other) => {
                r.problem(
                    at,
                    Severity::Error,
                    "attr.waits",
                    format!("waits={other} is not irreversible, scope or norec"),
                );
                None
            }
        };
        match a.pair("by") {
            None | Some("agent") => {}
            Some("daemon") => d.decided_by = Author::Daemon,
            Some("person") => d.decided_by = Author::Person,
            Some(by) => match by.strip_prefix("person@").map(str::parse::<ContentVersion>) {
                Some(Ok(v)) => {
                    d.decided_by = Author::Person;
                    d.confirmed_at = Some(v);
                }
                _ => r.problem(
                    at,
                    Severity::Error,
                    "attr.by",
                    format!("by={by} is not person@<version>, person or agent"),
                ),
            },
        }
        Content::Decision(d)
    } else {
        let texts: Vec<String> = pieces.iter().map(|p| r.joined(p)).collect();
        Content::Text {
            text: texts.join("\n\n"),
        }
    };
    let block = Block {
        id: id.to_string(),
        section,
        heading: (!words.is_empty()).then(|| words.to_string()),
        attrs,
        author,
        depends_on,
        rewrite: a.has_class("rewrite"),
        seen: true,
        content,
    };
    (block, decision_span)
}

/// Broken `re=`, duplicate suggestions, anchors that are gone.
fn check_threads(r: &mut Reader, doc: &Document, spans: &[BlockSpan]) {
    let at_of = |t: &Thread| {
        spans
            .iter()
            .flat_map(|b| &b.threads)
            .find(|s| s.id == t.id)
            .and_then(|s| s.messages.first().map(|m| m.lines.start))
            .unwrap_or(0)
    };
    let mut suggestions = Vec::new();
    for t in &doc.threads {
        let at = at_of(t);
        for m in &t.messages {
            if let Some(re) = &m.in_reply_to {
                let ok = t.message(re).is_some_and(|q| q.author == Author::Person);
                if !ok {
                    r.problem(
                        at,
                        Severity::Error,
                        "re",
                        format!("{} answers {re}, which is not a question in its thread", m.id),
                    );
                }
            }
        }
        for s in &t.suggestions {
            if suggestions.contains(&s.id) {
                r.problem(
                    at,
                    Severity::Error,
                    "suggestion.duplicate",
                    format!("suggestion {} is there twice", s.id),
                );
            }
            suggestions.push(s.id.clone());
        }
        if let Some(b) = doc.block(t.block()) {
            match anchor::resolve(&t.anchor, &b.text()) {
                Resolution::Orphaned => r.problem(
                    at,
                    Severity::Warning,
                    "anchor.orphaned",
                    format!(
                        "thread {}: «{}» is not in block {} any more",
                        t.id, t.anchor.quote, b.id
                    ),
                ),
                Resolution::Ambiguous { count } => r.problem(
                    at,
                    Severity::Warning,
                    "anchor.ambiguous",
                    format!(
                        "thread {}: «{}» is in block {} {count} times",
                        t.id, t.anchor.quote, b.id
                    ),
                ),
                _ => {}
            }
        }
    }
}
