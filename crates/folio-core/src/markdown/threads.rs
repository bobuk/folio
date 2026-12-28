//! Thread lines (SPEC §3): `q>` the person, `a>` the agent, `s>` a suggestion. A message
//! starts at its id line (`q> {#t0001.1 «quote» ctx="…" at=5}`), at a change of prefix or
//! at the start of a run; a run ends at a blank line or any other line. A message with no
//! id line (typed in a plain editor) gets the next id; folio writes it at its next write.

use std::ops::Range;

use super::attrs::{AttrList, Tok, parse_whole};
use super::kinds;
use super::lines::Line;
use super::selected;
use super::{MsgSpan, Seg, Severity, SugSpan, ThreadSpan};
use crate::model::{
    Anchor, Author, ContentVersion, Message, MessageId, OptionId, Part, PartKind, Suggestion, SuggestionId,
    SuggestionStatus, Thread, ThreadId, ThreadState,
};

/// A problem at a byte of the source.
pub type Problem = (usize, Severity, &'static str, String);

struct Msg {
    n: Option<u32>,
    prefix: &'static str,
    attrs: Option<(Range<usize>, AttrList)>,
    text: Vec<String>,
    lines: Seg,
}

struct Sug {
    attrs: (Range<usize>, AttrList),
    text: Vec<String>,
    lines: Seg,
}

struct Builder {
    id: Option<ThreadId>,
    block: String,
    messages: Vec<Msg>,
    suggestions: Vec<Sug>,
    last: Seg,
}

enum Cur {
    Msg(usize),
    Sug(usize),
}

/// Collects thread lines block by block.
#[derive(Default)]
pub struct Threads {
    list: Vec<Builder>,
    run: Option<(usize, Cur)>,
    pub problems: Vec<Problem>,
}

/// The thread prefix of a line.
pub fn prefix(text: &str) -> Option<&'static str> {
    ["q>", "a>", "s>"].into_iter().find(|p| text.starts_with(p))
}

fn seg(l: &Line) -> Seg {
    Seg {
        start: l.start,
        end: l.next,
        eol: l.has_eol(),
    }
}

fn grow(s: &mut Seg, l: &Line) {
    s.end = l.next;
    s.eol = l.has_eol();
}

impl Threads {
    /// A blank or other line ends the run.
    pub fn end_run(&mut self) {
        self.run = None;
    }

    fn problem(&mut self, at: usize, severity: Severity, rule: &'static str, message: String) {
        self.problems.push((at, severity, rule, message));
    }

    /// One thread line of `block`.
    pub fn line(&mut self, src: &str, block: &str, l: &Line) {
        let text = l.text(src);
        let p = prefix(text).expect("a thread line");
        let rest = &text[2..];
        let content = rest.strip_prefix(' ').unwrap_or(rest);
        let brace = parse_whole(content).filter(|a| matches!(a.tokens.first().map(|t| &t.tok), Some(Tok::Id(_))));
        let at = l.start + (text.len() - content.len());
        let id_range = l.start..l.end;
        match (p, brace) {
            ("s>", Some(attrs)) => {
                let Some((t, _)) = self.run else {
                    self.problem(
                        l.start,
                        Severity::Error,
                        "suggestion.place",
                        "a suggestion outside a thread".into(),
                    );
                    return;
                };
                let _ = at;
                self.list[t].suggestions.push(Sug {
                    attrs: (id_range, attrs),
                    text: Vec::new(),
                    lines: seg(l),
                });
                grow(&mut self.list[t].last, l);
                self.run = Some((t, Cur::Sug(self.list[t].suggestions.len() - 1)));
            }
            ("s>", None) => match self.run {
                Some((t, Cur::Sug(i))) => {
                    let s = &mut self.list[t].suggestions[i];
                    s.text.push(content.to_string());
                    grow(&mut s.lines, l);
                    grow(&mut self.list[t].last, l);
                }
                _ => self.problem(
                    l.start,
                    Severity::Error,
                    "suggestion.id",
                    "an s> line with no suggestion id line before it".into(),
                ),
            },
            (_, Some(attrs)) => {
                let id = attrs.id().unwrap_or_default();
                let Ok(id) = id.parse::<MessageId>() else {
                    self.problem(
                        l.start,
                        Severity::Error,
                        "message.id",
                        format!("{id} is not a message id"),
                    );
                    self.end_run();
                    return;
                };
                let t = self.thread_for(block, &id.thread, l.start);
                self.push_message(t, Some(id.n), p, Some((id_range, attrs)), None, l);
            }
            (_, None) => match self.run {
                Some((t, Cur::Msg(i))) if self.list[t].messages[i].prefix == p => {
                    let m = &mut self.list[t].messages[i];
                    m.text.push(content.to_string());
                    grow(&mut m.lines, l);
                    grow(&mut self.list[t].last, l);
                }
                Some((t, _)) => self.push_message(t, None, p, None, Some(content), l),
                None => {
                    self.list.push(Builder {
                        id: None,
                        block: block.to_string(),
                        messages: Vec::new(),
                        suggestions: Vec::new(),
                        last: seg(l),
                    });
                    self.push_message(self.list.len() - 1, None, p, None, Some(content), l);
                }
            },
        }
    }

    /// The thread an id line belongs to: the current one, one of this block with that
    /// id, or a new one.
    fn thread_for(&mut self, block: &str, id: &ThreadId, at: usize) -> usize {
        if let Some((t, _)) = self.run
            && self.list[t].id.as_ref() == Some(id)
        {
            return t;
        }
        let same = |b: &Builder| b.id.as_ref() == Some(id);
        if let Some(t) = self.list.iter().position(|b| same(b) && b.block == block) {
            return t;
        }
        if self.list.iter().any(same) {
            self.problem(
                at,
                Severity::Error,
                "thread.duplicate",
                format!("thread {id} is in two blocks"),
            );
        }
        self.list.push(Builder {
            id: Some(id.clone()),
            block: block.to_string(),
            messages: Vec::new(),
            suggestions: Vec::new(),
            last: Seg::default(),
        });
        self.list.len() - 1
    }

    fn push_message(
        &mut self,
        t: usize,
        n: Option<u32>,
        prefix: &'static str,
        attrs: Option<(Range<usize>, AttrList)>,
        first_text: Option<&str>,
        l: &Line,
    ) {
        let b = &mut self.list[t];
        b.messages.push(Msg {
            n,
            prefix,
            attrs,
            text: first_text.map(|s| vec![s.to_string()]).unwrap_or_default(),
            lines: seg(l),
        });
        if b.last == Seg::default() {
            b.last = seg(l);
        } else {
            grow(&mut b.last, l);
        }
        self.run = Some((t, Cur::Msg(b.messages.len() - 1)));
    }

    /// Gives every thread and message its id and builds them, with their spans by block.
    pub fn finish(mut self) -> (Vec<Thread>, Vec<(String, ThreadSpan)>, Vec<Problem>) {
        let mut next = self
            .list
            .iter()
            .filter_map(|b| b.id.as_ref())
            .map(|t| t.number() + 1)
            .max()
            .unwrap_or(1);
        let mut threads = Vec::new();
        let mut spans = Vec::new();
        let list = std::mem::take(&mut self.list);
        for b in list {
            let id = match b.id.clone() {
                Some(id) => id,
                None => {
                    let id = ThreadId::from_number(next).unwrap_or_else(|| ThreadId::from_number(0).expect("id 0"));
                    next += 1;
                    let at = b.messages.first().map_or(0, |m| m.lines.start);
                    self.problem(
                        at,
                        Severity::Warning,
                        "message.no_id",
                        format!("thread {id} has no id line yet; folio fmt writes it"),
                    );
                    id
                }
            };
            let (thread, span) = self.build(id, b);
            threads.push(thread);
            spans.push(span);
        }
        (threads, spans, self.problems)
    }

    fn build(&mut self, id: ThreadId, b: Builder) -> (Thread, (String, ThreadSpan)) {
        let mut messages: Vec<Message> = Vec::new();
        let mut msg_spans = Vec::new();
        let mut taken = 0u32;
        let mut anchor = Anchor::whole(&b.block);
        let mut state = ThreadState::Open;
        for m in b.messages {
            let n = m.n.unwrap_or(taken + 1);
            if messages.iter().any(|x| x.id.n == n) {
                self.problem(
                    m.lines.start,
                    Severity::Error,
                    "message.duplicate",
                    format!("message {id}.{n} is there twice"),
                );
            }
            taken = taken.max(n);
            let mid = MessageId::new(id.clone(), n);
            let attrs = m.attrs.as_ref().map(|(_, a)| a);
            let author = match (m.prefix, attrs.and_then(|a| a.pair("by"))) {
                (_, Some("daemon")) => Author::Daemon,
                ("q>", _) => Author::Person,
                _ => Author::Agent,
            };
            let in_reply_to = match attrs.and_then(|a| a.pair("re")) {
                Some(re) => match re.parse::<MessageId>() {
                    Ok(r) => Some(r),
                    Err(_) => {
                        self.problem(
                            m.lines.start,
                            Severity::Error,
                            "re",
                            format!("re={re} is not a message id"),
                        );
                        None
                    }
                },
                None if m.attrs.is_none() && author == Author::Agent => messages
                    .iter()
                    .rev()
                    .find(|x| x.author == Author::Person)
                    .map(|x| x.id.clone()),
                None => None,
            };
            if n == 1
                && let Some(a) = attrs
            {
                anchor = anchor_of(&b.block, a);
                match part_of(a) {
                    Ok(part) => anchor.part = part,
                    Err(why) => {
                        // It names a part folio cannot find: never the answer of the block.
                        anchor.part = Some(Part::of(PartKind::Unknown));
                        self.problem(
                            m.lines.start,
                            Severity::Error,
                            "anchor.part",
                            format!("thread {id}: {why}"),
                        );
                    }
                }
                if a.has_word("closed") {
                    state = ThreadState::Closed;
                }
            }
            let (kind, activations, faults) = attrs.map(|a| kinds::read(a, author)).unwrap_or_default();
            for (severity, rule, words) in faults {
                self.problem(m.lines.start, severity, rule, words);
            }
            messages.push(Message {
                id: mid.clone(),
                author,
                text: m.text.join("\n"),
                in_reply_to,
                kind,
                activations,
                selected: attrs.filter(|_| author == Author::Person).and_then(selected::read),
            });
            msg_spans.push(MsgSpan {
                id: mid,
                id_line: m.attrs,
                prefix: m.prefix,
                lines: m.lines,
            });
        }
        let mut suggestions = Vec::new();
        let mut sug_spans = Vec::new();
        for s in b.suggestions {
            let a = &s.attrs.1;
            let at = s.lines.start;
            let Ok(sid) = a.id().unwrap_or_default().parse::<SuggestionId>() else {
                self.problem(
                    at,
                    Severity::Error,
                    "suggestion.id",
                    "s> needs a suggestion id like #s0001".into(),
                );
                continue;
            };
            let Some(base) = a.pair("base").and_then(|v| v.parse::<ContentVersion>().ok()) else {
                self.problem(
                    at,
                    Severity::Error,
                    "suggestion.base",
                    format!("suggestion {sid} needs base=<version>"),
                );
                continue;
            };
            let status = match a.pair("status").unwrap_or("proposed") {
                "proposed" => SuggestionStatus::Proposed,
                "accepted" => SuggestionStatus::Accepted,
                "rejected" => SuggestionStatus::Rejected,
                "stale" => SuggestionStatus::Stale,
                other => {
                    self.problem(
                        at,
                        Severity::Error,
                        "suggestion.status",
                        format!("status={other} is not a suggestion status"),
                    );
                    SuggestionStatus::Proposed
                }
            };
            let in_reply_to = a.pair("re").and_then(|r| r.parse().ok());
            suggestions.push(Suggestion {
                id: sid.clone(),
                in_reply_to,
                base,
                text: s.text.join("\n"),
                status,
            });
            sug_spans.push(SugSpan {
                id: sid,
                id_line: s.attrs,
                lines: s.lines,
            });
        }
        let span = ThreadSpan {
            id: id.clone(),
            messages: msg_spans,
            suggestions: sug_spans,
            last: b.last,
        };
        let thread = Thread {
            id,
            anchor,
            state,
            messages,
            suggestions,
        };
        (thread, (b.block, span))
    }
}

/// The anchor of a first message: `«quote»`, `ctx="prefix|quote|suffix"`, `at=N`.
fn anchor_of(block: &str, a: &AttrList) -> Anchor {
    let quote = a.quote().unwrap_or_default().to_string();
    if quote.is_empty() {
        return Anchor::whole(block);
    }
    let (prefix, suffix) = match a.pair("ctx") {
        Some(ctx) => {
            let mid = format!("|{quote}|");
            match ctx.find(&mid) {
                Some(i) => (ctx[..i].to_string(), ctx[i + mid.len()..].to_string()),
                None => match (ctx.find('|'), ctx.rfind('|')) {
                    (Some(i), Some(j)) if i < j => (ctx[..i].to_string(), ctx[j + 1..].to_string()),
                    _ => (String::new(), String::new()),
                },
            }
        }
        None => (String::new(), String::new()),
    };
    let start: usize = a.pair("at").and_then(|v| v.parse().ok()).unwrap_or(0);
    Anchor {
        block: block.to_string(),
        part: None,
        end: start + quote.chars().count(),
        quote,
        prefix,
        suffix,
        start,
    }
}

/// The part of a decision a first message is on: `part=<name>`, and `option=<id>` for a label
/// or a text.
fn part_of(a: &AttrList) -> Result<Option<Part>, String> {
    let Some(name) = a.pair("part") else {
        return match a.pair("option") {
            Some(_) => Err("option= needs part=option_label or part=option_text".into()),
            None => Ok(None),
        };
    };
    let kind: PartKind = name
        .parse()
        .map_err(|_| format!("part={name} is not a part of a decision"))?;
    let option = match (a.pair("option"), kind.of_option()) {
        (Some(id), true) => Some(id.parse().map_err(|_| format!("option={id} is not an option id"))?),
        (None, true) => return Err(format!("part={name} needs option=<id>")),
        (Some(_), false) => return Err(format!("part={name} takes no option=")),
        (None, false) => None,
    };
    if a.quote().is_none_or(str::is_empty) {
        return Err(format!("part={name} needs the «quote»"));
    }
    Ok(Some(Part { kind, option }))
}

/// The first id line's attributes for the thread itself (its anchor and state), on top of
/// the ones written (`base`). The message's own kind stays as it is in `base`: a message with
/// none gets none because its thread changed.
pub fn first_attrs(t: &Thread, base: Option<&AttrList>) -> AttrList {
    let mut a = base
        .cloned()
        .unwrap_or_else(|| AttrList::new(&MessageId::new(t.id.clone(), 1).to_string()));
    let anchor = &t.anchor;
    if anchor.is_whole_block() {
        a.set_quote(None);
        a.set_pair("ctx", None);
        a.set_pair("at", None);
    } else {
        a.set_quote(Some(&anchor.quote));
        let ctx = (!anchor.prefix.is_empty() || !anchor.suffix.is_empty())
            .then(|| format!("{}|{}|{}", anchor.prefix, anchor.quote, anchor.suffix));
        a.set_pair("ctx", ctx.as_deref());
        let at = (anchor.start > 0).then(|| anchor.start.to_string());
        a.set_pair("at", at.as_deref());
    }
    match &anchor.part {
        // Broken metadata stays as it is written.
        Some(part) if part.kind == PartKind::Unknown => {}
        part => {
            a.set_pair("part", part.as_ref().map(|p| p.kind.name()));
            let option = part.as_ref().and_then(|p| p.option.as_ref());
            a.set_pair("option", option.map(OptionId::as_str));
        }
    }
    a.set_word("closed", t.closed());
    a
}

/// The id line's attributes of message `m` of `t`, whole, on top of the ones written.
pub fn message_attrs(t: &Thread, m: &Message, base: Option<&AttrList>) -> AttrList {
    let mut a = if m.id.n == 1 {
        first_attrs(t, base)
    } else {
        let mut a = base.cloned().unwrap_or_else(|| AttrList::new(&m.id.to_string()));
        let re = m.in_reply_to.as_ref().map(ToString::to_string);
        a.set_pair("re", re.as_deref());
        a.set_pair("by", (m.author == Author::Daemon).then_some("daemon"));
        a
    };
    kinds::write(&mut a, m);
    selected::write(&mut a, m);
    a
}

pub fn suggestion_attrs(s: &Suggestion, base: Option<&AttrList>) -> AttrList {
    let mut a = base.cloned().unwrap_or_else(|| AttrList::new(s.id.as_str()));
    a.set_pair("base", Some(&s.base.to_string()));
    let status = match s.status {
        SuggestionStatus::Proposed => "proposed",
        SuggestionStatus::Accepted => "accepted",
        SuggestionStatus::Rejected => "rejected",
        SuggestionStatus::Stale => "stale",
    };
    a.set_pair("status", Some(status));
    let re = s.in_reply_to.as_ref().map(ToString::to_string);
    a.set_pair("re", re.as_deref());
    a
}

/// The lines of a message or suggestion text under `prefix` (`q>` alone for an empty line).
pub fn text_lines(prefix: &str, text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n')
        .map(|l| {
            if l.is_empty() {
                prefix.to_string()
            } else {
                format!("{prefix} {l}")
            }
        })
        .collect()
}
