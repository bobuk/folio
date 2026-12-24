//! A plan about notes in a test's own folder, and what a person, an agent and a plain editor do to
//! it. The tests give the time.

use std::path::{Path, PathBuf};

use folio::host::revert;
use folio::host::{self, Applied, Because, DocFile, Event, Me, Paths, history, picks};
use folio_core::{
    Action, BlockHistory, Body, Cause, CharRange, Choice, Content, ContentVersion, Document, Kind, MessageKind, Op,
    Passage, Preview, Revert, Stopped, SuggestionId, ThreadId, Writer,
};

use super::{Sandbox, sandbox};

pub const NOTES: &str = "---
folio: 1
title: Notes
owner: someone
---

## Goal {#goal .wide note=\"keep me\"}

Keep every note in one place.

## Store {#store .decision by=agent}

Where do notes live?

- [x] a) SQLite: one file {rec}
- [ ] b) Files: one per note
- own:

Copying is easy.

## Sync {#sync .decision by=agent}

When do notes sync?

- [x] a) At night: once a day
- [ ] b) At once: on each change
- own:

Less traffic.

## Steps {#steps depends_on=store,sync}

Write the reader.

Then the writer.

Then the tests.

## Risks {#risks depends_on=store}

A full disk.
";

pub struct Notes {
    computer: Sandbox,
    dir: PathBuf,
}

pub fn notes() -> Notes {
    Notes::new(NOTES)
}

/// The words of a version: a text, or `question [answer]`.
pub fn words(p: &Passage) -> String {
    match &p.body {
        Body::Text(t) => t.clone(),
        Body::Decision(q) => {
            let answer = match &q.choice {
                Some(Choice::Option(c)) => c.as_str(),
                Some(Choice::Own(c)) => c.as_str(),
                None => "",
            };
            format!("{} [{answer}]", q.question)
        }
    }
}

impl Notes {
    /// The file as an editor makes it: folio has never written it.
    pub fn new(text: &str) -> Notes {
        let computer = sandbox();
        let dir = computer.path();
        std::fs::write(dir.join("plan.md"), text).unwrap();
        Notes { computer, dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn file(&self) -> DocFile {
        self.computer.doc("plan.md")
    }

    pub fn paths(&self) -> Paths {
        Paths::of(&self.file())
    }

    pub fn text(&self) -> String {
        std::fs::read_to_string(self.file()).unwrap()
    }

    pub fn doc(&self) -> Document {
        host::document(&self.file()).unwrap()
    }

    pub fn body(&self, block: &str) -> String {
        words(&Passage::of(self.doc().block(block).unwrap()))
    }

    /// folio's own files about the document, by name.
    pub fn sidecars(&self) -> Vec<(String, Vec<u8>)> {
        let all = std::fs::read_dir(self.paths().dir).into_iter().flatten().flatten();
        let mut all: Vec<_> = all
            .map(|e| {
                (
                    e.file_name().to_string_lossy().into_owned(),
                    std::fs::read(e.path()).unwrap_or_default(),
                )
            })
            .collect();
        all.sort();
        all
    }

    /// Writes over the file as a plain editor does.
    pub fn by_hand(&self, from: &str, to: &str) {
        let text = self.text();
        assert!(text.contains(from), "no {from:?} in {text}");
        std::fs::write(self.file(), text.replacen(from, to, 1)).unwrap();
    }

    pub fn apply(&self, op: Op, at: i64) -> Applied {
        host::apply(&self.file(), op, at).unwrap()
    }

    pub fn person(&self, kind: Kind, at: i64) -> Applied {
        self.apply(Op::person(kind), at)
    }

    /// The version the person looks at.
    fn base(&self, block: &str) -> Option<ContentVersion> {
        self.doc().block(block).map(|b| b.content_version())
    }

    pub fn pick(&self, block: &str, option: usize, at: i64) -> Applied {
        let (block, base) = (block.into(), self.base(block));
        self.person(Kind::Pick { block, option, base }, at)
    }

    pub fn own(&self, block: &str, text: &str, at: i64) -> Applied {
        let (block, text, base) = (block.into(), text.into(), self.base(block));
        self.person(Kind::Own { block, text, base }, at)
    }

    pub fn edit(&self, block: &str, text: &str, at: i64) -> Applied {
        let (block, text, base) = (block.into(), text.into(), self.base(block));
        self.person(Kind::Edit { block, base, text }, at)
    }

    pub fn revision(&self, block: &str, text: &str) -> Op {
        let doc = self.doc();
        Op::agent(Kind::Revise {
            block: block.into(),
            base: doc.block(block).unwrap().content_version(),
            content: Content::Text { text: text.into() },
            depends_on: None,
            heading: None,
        })
    }

    pub fn revise(&self, block: &str, text: &str, at: i64) -> Applied {
        self.apply(self.revision(block, text), at)
    }

    pub fn revise_for(&self, block: &str, text: &str, why: &Because, at: i64) -> host::Result<Applied> {
        host::apply_because(&Me::default(), &self.file(), self.revision(block, text), why, at)
    }

    /// The person asks about the first `quote` in a block, or the whole of it.
    pub fn ask(&self, block: &str, quote: Option<&str>, at: i64) -> ThreadId {
        let text = self.doc().block(block).unwrap().text();
        let range = quote.map(|q| {
            let start = text[..text.find(q).unwrap()].chars().count();
            CharRange {
                start,
                end: start + q.chars().count(),
            }
        });
        let kind = Kind::Ask {
            thread: None,
            block: block.into(),
            range,
            text: "Why so?".into(),
            kind: MessageKind::Question,
        };
        self.person(kind, at).document.threads.last().unwrap().id.clone()
    }

    pub fn answer(&self, thread: &ThreadId, text: &str, at: i64) {
        let (thread, text) = (thread.clone(), text.into());
        self.apply(Op::agent(Kind::Answer { thread, to: None, text }), at);
    }

    /// The agent suggests other words for the thread's.
    pub fn suggest(&self, thread: &ThreadId, text: &str, at: i64) -> SuggestionId {
        let doc = self.doc();
        let block = doc.thread(thread).unwrap().block().to_string();
        let kind = Kind::Suggest {
            thread: thread.clone(),
            id: None,
            to: None,
            base: doc.block(&block).unwrap().content_version(),
            text: text.into(),
        };
        let doc = self.apply(Op::agent(kind), at).document;
        doc.thread(thread).unwrap().suggestions.last().unwrap().id.clone()
    }

    pub fn accept(&self, suggestion: &SuggestionId, at: i64) -> Applied {
        let base = self.doc().suggestion(suggestion).unwrap().1.base;
        let suggestion = suggestion.clone();
        self.person(Kind::Accept { suggestion, base }, at)
    }

    pub fn history(&self, block: &str) -> BlockHistory {
        self.history_at(block, 900)
    }

    pub fn history_at(&self, block: &str, at: i64) -> BlockHistory {
        history::of_block(&self.file(), block, at)
    }

    /// The versions of a block, the oldest first: who, why and its words.
    pub fn told(&self, block: &str) -> Vec<(Writer, Cause, String)> {
        let h = self.history(block);
        assert_eq!(h.unsaved, None);
        let all = h.versions.into_iter().rev();
        all.map(|v| (v.by, v.cause, v.words.as_ref().map(words).unwrap_or_default()))
            .collect()
    }

    /// The number of the version of a block with these words.
    pub fn version(&self, block: &str, said: &str) -> u64 {
        let h = self.history(block);
        let mut all = h.versions.iter();
        let v = all.find(|v| v.words.as_ref().is_some_and(|w| words(w) == said));
        v.unwrap_or_else(|| panic!("{block} never said {said:?}: {h:?}")).id
    }

    pub fn restoring(&self, block: &str, said: &str) -> Revert {
        Revert::Restore {
            block: block.into(),
            version: self.version(block, said),
        }
    }

    pub fn preview(&self, r: &Revert) -> Result<Preview, Stopped> {
        revert::preview(&self.file(), r)
    }

    /// Previews and commits at once.
    pub fn revert(&self, r: &Revert, at: i64) -> Result<Applied, Stopped> {
        let seen = self.preview(r)?;
        revert::revert(&self.file(), r, &seen, at)
    }

    pub fn restore(&self, block: &str, said: &str, at: i64) -> Applied {
        self.revert(&self.restoring(block, said), at).unwrap()
    }

    pub fn undo(&self, a: Action, at: i64) -> Result<Applied, Stopped> {
        self.revert(&Revert::Undo(Box::new(a)), at)
    }

    pub fn working(&self, block: &str, event: u64, complete: bool, at: i64) -> host::Result<()> {
        let said = picks::Said {
            complete,
            ..picks::Said::default()
        };
        picks::working(&self.file(), block, event, &said, at)
    }

    pub fn log(&self) -> Vec<Event> {
        host::events_since(&self.file(), None).0
    }

    /// The blocks the agent has to rewrite.
    pub fn marked(&self) -> Vec<String> {
        let doc = self.doc();
        let marked = doc.blocks.iter().filter(|b| b.rewrite);
        marked.map(|b| b.id.clone()).collect()
    }

    pub fn confirmed(&self, block: &str) -> bool {
        let doc = self.doc();
        doc.block(block).unwrap().content.decision().unwrap().confirmed()
    }
}
