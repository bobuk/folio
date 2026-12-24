//! The tasks of a finished document: which blocks and items give one, what goes with it, the
//! person's edits over them, and the exact words that would go out.

#[path = "tasks/edits.rs"]
mod edits;
#[path = "tasks/extraction.rs"]
mod extraction;
#[path = "tasks/outgoing.rs"]
mod outgoing;

use folio_core::Document;
use folio_core::markdown::parse;
use folio_core::tasks::{Destination, Edit, EditError, Edits, Plan, Preview, Record, Relations, Report, Task, TaskId};

/// A finished document with the blocks of `body`.
fn doc(body: &str) -> Document {
    let src = format!("---\nfolio: 1\ntitle: Offline notes\nstate: done\ndone_at: 1000\n---\n\n{body}");
    let p = parse(&src);
    let faults: Vec<_> = p.diagnostics.iter().filter(|d| d.rule != "depends_on").collect();
    assert!(faults.is_empty(), "{faults:?}");
    p.doc
}

/// Three step blocks and a decision, with edges only where `depends_on` says so.
const PLAN: &str = "## Goal {#goal}

Notes open with no network.

## Store {#store .decision by=agent}

Where do notes live?

- [x] a) SQLite {rec}
- [ ] b) Files
- own:

One store.

## Steps {#steps depends_on=store}

1. Make a table.
2. Read it first.

## Release {#release .steps depends_on=steps}

Ship it on Monday.

## Docs {#step-docs}

- Write a page.
";

fn plan(doc: &Document, edits: &Edits) -> Plan {
    edits.over(doc)
}

fn titled<'a>(p: &'a Plan, title: &str) -> &'a Task {
    let found = p.tasks.iter().find(|t| t.title == title);
    found.unwrap_or_else(|| panic!("no task «{title}» in {:?}", titles(p)))
}

fn id(p: &Plan, title: &str) -> TaskId {
    titled(p, title).id.clone()
}

fn titles(p: &Plan) -> Vec<&str> {
    p.tasks.iter().map(|t| t.title.as_str()).collect()
}

/// The titles of the tasks before `title`.
fn before<'a>(p: &'a Plan, title: &str) -> Vec<&'a str> {
    let ids = &titled(p, title).depends_on;
    ids.iter().map(|d| p.task(d).unwrap().title.as_str()).collect()
}

/// `edits` with one more, when nothing was sent.
fn with(doc: &Document, edits: &Edits, edit: Edit) -> Result<Edits, EditError> {
    edits.with(doc, &edit, |_| false)
}

fn record(edits: Edits, to: Destination, relations: Relations) -> Record {
    Record {
        edits,
        destination: Some(to),
        report: Some(Report::ready(relations)),
        ..Record::new("0123456789abcdef".into())
    }
}

fn file() -> Destination {
    Destination::Markdown { file: "TODO.md".into() }
}

fn preview(doc: &Document, r: &Record) -> Preview {
    Preview::of(doc, r, &[], false)
}
