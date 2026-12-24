//! The op commands: each builds one folio op with its precondition and applies it to the
//! file under its lock. On success they print what the op made, one per line: `message
//! <id>`, `instruction <id> <activation> <state>`, `suggestion <id> <status>`, `thread <id>`,
//! `block <id> <version>`, `removed <id>`.

use std::io::Read;
use std::path::Path;

use folio_core::markdown::parse;
use folio_core::{
    Attrs, Author, CharRange, Content, ContentVersion, Document, Kind, MessageId, MessageKind, NewBlock, Op, Report,
    ReportOutcome, Resolution, SuggestionId, ThreadId,
};

use crate::cli::{Command, KindArg, ReasonArgs, Who};
use crate::commands::parts::Words;
use crate::host::{self, Because, HostError, Result, events, option_index};

/// The words of a text argument; `-` reads stdin. A trailing line break goes.
pub fn text(arg: &str) -> Result<String> {
    if arg != "-" {
        return Ok(arg.to_string());
    }
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s)?;
    Ok(s.trim_end_matches(['\n', '\r']).to_string())
}

pub fn usage(m: impl Into<String>) -> HostError {
    HostError::Usage(m.into())
}

pub fn version(v: &str) -> Result<ContentVersion> {
    v.parse()
        .map_err(|_| usage(format!("{v} is not a content version (32 hex characters)")))
}

fn message(s: &str) -> Result<MessageId> {
    s.parse()
        .map_err(|_| usage(format!("{s} is not a message id like t0001.1")))
}

fn thread(s: &str) -> Result<ThreadId> {
    let t = s.split('.').next().unwrap_or(s);
    t.parse()
        .map_err(|_| usage(format!("{s} is not a thread id like t0001")))
}

fn asked(instruction: bool) -> MessageKind {
    if instruction {
        MessageKind::Instruction
    } else {
        MessageKind::Question
    }
}

/// The write is done, but the history of the blocks missed it.
pub fn warn_unsaved(why: Option<&String>) {
    if let Some(why) = why {
        eprintln!("folio: the file is written, but its versions are not in the history: {why}");
    }
}

/// A unit value of the model as its JSON and the file have it: `not_performed`, `stale`.
pub fn word(v: impl serde::Serialize) -> String {
    let v = serde_json::to_value(v).unwrap_or_default();
    v.as_str().unwrap_or_default().to_string()
}

fn deps(d: &Option<String>) -> Option<Vec<String>> {
    d.as_ref().map(|d| {
        d.split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect()
    })
}

/// A block body as the file has it: text, or a decision's question, task list and reason.
pub fn body(text: &str, decision: bool) -> Result<Content> {
    if !decision {
        return Ok(Content::Text { text: text.to_string() });
    }
    let p = parse(&format!("---\nfolio: 1\n---\n\n## {{#body .decision}}\n\n{text}\n"));
    if let Some(d) = p
        .diagnostics
        .iter()
        .find(|d| d.severity == folio_core::markdown::Severity::Error)
    {
        return Err(usage(format!("the decision does not read: {}", d.message)));
    }
    match p.doc.blocks.as_slice() {
        [b] => Ok(b.content.clone()),
        _ => Err(usage("the body holds a heading with an id; give one block's body")),
    }
}

fn who(cli: Option<Who>, default: Author) -> Author {
    match cli {
        Some(Who::Person) => Author::Person,
        Some(Who::Agent) => Author::Agent,
        None => default,
    }
}

pub fn char_range(r: &str) -> Result<CharRange> {
    let (a, b) = r.split_once("..").ok_or_else(|| usage("--range is START..END"))?;
    match (a.parse(), b.parse()) {
        (Ok(start), Ok(end)) => Ok(CharRange { start, end }),
        _ => Err(usage("--range is START..END in characters")),
    }
}

fn range(doc: &Document, block: &str, quote: Option<&str>, range: Option<&str>) -> Result<Option<CharRange>> {
    if let Some(r) = range {
        return char_range(r).map(Some);
    }
    let Some(q) = quote else { return Ok(None) };
    match events::find_quote(doc, block, q) {
        None => Err(HostError::NotFound(format!("block {block} does not exist"))),
        Some(Resolution::Resolved { start, end }) => Ok(Some(CharRange { start, end })),
        Some(Resolution::Ambiguous { count }) => Err(HostError::Refused(format!(
            "«{q}» is in block {block} {count} times; give --range"
        ))),
        Some(_) => Err(HostError::NotFound(format!("«{q}» is not in block {block}"))),
    }
}

/// Builds the op of an op command; `None` for other commands.
pub fn op(cmd: &Command, doc: &Document, cli: Option<Who>, now: i64) -> Result<Option<Op>> {
    let agent = |k| Op {
        by: who(cli, Author::Agent),
        kind: k,
    };
    let person = |k| Op {
        by: who(cli, Author::Person),
        kind: k,
    };
    Ok(Some(match cmd {
        Command::Ask {
            block,
            part: Some(part),
            option,
            quote,
            range: r,
            instruction,
            text: t,
            ..
        } => {
            let words = Words {
                quote: quote.as_deref(),
                range: r.as_deref(),
            };
            person(Kind::AskPart {
                thread: None,
                block: block.clone(),
                words: super::parts::words(doc, block, part, option.as_deref(), words)?,
                text: text(t)?,
                kind: asked(*instruction),
            })
        }
        Command::Ask {
            block,
            quote,
            range: r,
            instruction,
            text: t,
            ..
        } => person(Kind::Ask {
            thread: None,
            block: block.clone(),
            range: range(doc, block, quote.as_deref(), r.as_deref())?,
            text: text(t)?,
            kind: asked(*instruction),
        }),
        Command::Reply {
            to,
            instruction,
            text: t,
            ..
        } => person(Kind::Reply {
            thread: thread(to)?,
            text: text(t)?,
            kind: asked(*instruction),
        }),
        Command::Kind { message: m, kind, .. } => person(Kind::SetKind {
            message: message(m)?,
            kind: asked(*kind == KindArg::Instruction),
        }),
        Command::Report {
            to,
            activation,
            not_performed,
            text: t,
            ..
        } => agent(Kind::Report {
            message: message(to)?,
            activation: *activation,
            report: Report {
                outcome: if *not_performed {
                    ReportOutcome::NotPerformed
                } else {
                    ReportOutcome::Completed
                },
                text: text(t)?,
            },
        }),
        Command::Answer { to, text: t, .. } => {
            let to = message(to)?;
            agent(Kind::Answer {
                thread: to.thread.clone(),
                to: Some(to),
                text: text(t)?,
            })
        }
        Command::Suggest { to, base, text: t, .. } => {
            let to = message(to)?;
            agent(Kind::Suggest {
                thread: to.thread.clone(),
                id: None,
                to: Some(to),
                base: version(base)?,
                text: text(t)?,
            })
        }
        Command::Revise {
            block,
            base,
            heading,
            depends_on,
            text: t,
            ..
        } => {
            let old = doc
                .block(block)
                .ok_or_else(|| HostError::NotFound(format!("block {block} does not exist")))?;
            let mut content = body(&text(t)?, old.content.decision().is_some())?;
            if let (Content::Decision(new), Some(was)) = (&mut content, old.content.decision()) {
                new.waits = was.waits;
                new.product = was.product;
            }
            agent(Kind::Revise {
                block: block.clone(),
                base: version(base)?,
                content,
                depends_on: deps(depends_on),
                heading: heading.clone(),
            })
        }
        Command::Remove { block, base, .. } => agent(Kind::Remove {
            block: block.clone(),
            base: version(base)?,
        }),
        Command::Add {
            block,
            after,
            heading,
            section,
            decision,
            waits,
            product,
            depends_on,
            text: t,
            ..
        } => {
            let mut content = body(&text(t)?, *decision)?;
            if let Content::Decision(d) = &mut content {
                d.product = *product;
                d.waits = match waits.as_deref() {
                    None => None,
                    Some(w) => Some(
                        serde_json::from_value(serde_json::Value::from(w))
                            .map_err(|_| usage(format!("--waits is irreversible, scope or norec, not {w}")))?,
                    ),
                };
            }
            let section = match section.as_deref() {
                None => None,
                Some(s) => Some(serde_json::from_value(serde_json::Value::from(s)).map_err(|_| {
                    usage(format!(
                        "--section is goal, what, bounds, check or finding_out, not {s}"
                    ))
                })?),
            };
            agent(Kind::Add {
                after: after.clone(),
                block: NewBlock {
                    id: block.clone(),
                    section,
                    heading: heading.clone(),
                    attrs: Attrs::default(),
                    depends_on: deps(depends_on).unwrap_or_default(),
                    content,
                },
            })
        }
        Command::Pick {
            block,
            option,
            own,
            base,
            ..
        } => {
            let base = base.as_deref().map(version).transpose()?;
            match (option, own) {
                (_, Some(own)) => person(Kind::Own {
                    block: block.clone(),
                    text: text(own)?,
                    base,
                }),
                (Some(o), None) => agent(Kind::Pick {
                    block: block.clone(),
                    option: option_index(doc, block, o)?,
                    base,
                }),
                (None, None) => return Err(usage("give an OPTION or --own TEXT")),
            }
        }
        Command::Accept { suggestion, base, .. } => {
            let id: SuggestionId = suggestion
                .parse()
                .map_err(|_| usage(format!("{suggestion} is not a suggestion id")))?;
            let base = match base {
                Some(b) => version(b)?,
                None => doc
                    .suggestion(&id)
                    .map(|(_, s)| s.base)
                    .ok_or_else(|| HostError::NotFound(format!("suggestion {id} does not exist")))?,
            };
            person(Kind::Accept { suggestion: id, base })
        }
        Command::Reject { suggestion, .. } => person(Kind::Reject {
            suggestion: suggestion
                .parse()
                .map_err(|_| usage(format!("{suggestion} is not a suggestion id")))?,
        }),
        Command::Close { thread: t, .. } => agent(Kind::CloseThread { thread: thread(t)? }),
        Command::Reopen { thread: Some(t), .. } => agent(Kind::ReopenThread { thread: thread(t)? }),
        Command::Reopen { thread: None, .. } => person(Kind::Reopen),
        Command::Done { .. } => person(Kind::Done { at: now }),
        _ => return Ok(None),
    }))
}

/// The reasons an op command gives; none for a command that takes none.
pub fn because(cmd: &Command) -> Result<Because> {
    let why = match cmd {
        Command::Revise { why, .. } | Command::Add { why, .. } | Command::Remove { why, .. } => why,
        _ => return Ok(Because::default()),
    };
    let ReasonArgs {
        reason,
        reason_message,
        reason_decision,
        reason_choice,
    } = why;
    Ok(Because {
        decision: reason_decision.clone().zip(reason_choice.clone()),
        message: reason_message.as_deref().map(message).transpose()?,
        text: reason.clone(),
    })
}

/// Applies an op command and prints what it made.
pub fn run(file: &Path, op: Op, why: &Because, now: i64) -> Result<i32> {
    let before = host::document(file)?;
    let a = host::apply_because(&host::Me::from_env(), file, op, why, now)?;
    for t in &a.document.threads {
        let old = before.thread(&t.id);
        if old.is_none() {
            println!("thread {}", t.id);
        }
        for m in &t.messages {
            if old.is_none_or(|o| o.message(&m.id).is_none()) {
                println!("message {}", m.id);
            }
            let was = old.and_then(|o| o.message(&m.id));
            if let (Some(n), Some(state)) = (m.activation(), m.instruction_state())
                && was.is_none_or(|w| w.activations != m.activations)
            {
                println!("instruction {} {n} {}", m.id, word(state));
            }
        }
        for s in &t.suggestions {
            let was = old.and_then(|o| o.suggestions.iter().find(|x| x.id == s.id));
            if was.map(|w| w.status) != Some(s.status) {
                println!("suggestion {} {}", s.id, word(s.status));
            }
        }
    }
    for b in &a.document.blocks {
        let v = b.content_version();
        if before.block(&b.id).map(|o| o.content_version()) != Some(v) {
            println!("block {} {v}", b.id);
        }
    }
    for id in &a.changes.removed {
        println!("removed {id}");
    }
    if a.document.done() && !before.done() {
        println!("done");
    }
    if let Some(why) = &a.untracked {
        eprintln!("folio: the change is made, but the window will not mark it: {why}");
    }
    warn_unsaved(a.unsaved.as_ref());
    if let Some(c) = &a.conflict {
        eprintln!(
            "folio: the file had lost {}; folio's last version is in {}",
            a.lost.join(", "),
            c.display()
        );
    }
    Ok(0)
}
