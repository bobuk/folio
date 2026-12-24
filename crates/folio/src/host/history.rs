//! The versions of every block (SPEC §4): `history` in the document's state, JSON lines: a header,
//! then one whole version a line, the oldest first. The document has none of it, and what the person
//! has read ([`super::changes`]) says nothing about it: reading a change takes no version away.
//!
//! A block is not kept until it changes; then its words before the change come first. Every
//! version is written after the document is, under its lock. What changed past folio is found by
//! the next look ([`Log::sync`]). The file never grows over [`MOST`] bytes: the oldest versions go.

use std::fs;
use std::io;

use folio_core::{Author, BlockHistory, Cause, Document, Kind, Op, Passage, Reason, Version, Writer};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::store::{Paths, append, lock, steady, write_atomic};
use super::{DocFile, Result, read, unknown};

/// The most bytes of the file of one document.
pub const MOST: usize = 10 * 1024 * 1024;

/// The version of the file.
const VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    folio_history: u32,
}

/// One line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Saved {
    id: u64,
    block: String,
    at: i64,
    by: Writer,
    cause: Cause,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reasons: Vec<Reason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    words: Option<Passage>,
    /// Of words too long to keep: enough to know them again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    digest: Option<String>,
}

fn digest(p: &Passage) -> String {
    let hash = Sha256::digest(serde_json::to_vec(p).unwrap_or_default());
    hash[..16].iter().map(|b| format!("{b:02x}")).collect()
}

impl Saved {
    fn says(&self, p: &Passage) -> bool {
        match &self.words {
            Some(w) => w.reads_as(p),
            None => self.digest.as_ref() == Some(&digest(p)),
        }
    }

    fn version(&self) -> Version {
        Version {
            id: self.id,
            at: self.at,
            by: self.by,
            cause: self.cause.clone(),
            reasons: self.reasons.clone(),
            words: self.words.clone(),
        }
    }
}

/// A line as it is in the file, and what it says; `None`: it does not read.
struct Line {
    raw: Vec<u8>,
    saved: Option<Saved>,
}

/// Why a new version is there, and who made it.
pub(super) struct Why {
    by: Writer,
    cause: Cause,
    /// The block the reasons are about.
    target: Option<String>,
    reasons: Vec<Reason>,
}

impl Why {
    pub fn of(doc: &Document, op: &Op, target: Option<String>, reasons: Vec<Reason>) -> Why {
        let decision = |id: &str| doc.block(id).is_some_and(|b| b.content.decision().is_some());
        let cause = match &op.kind {
            Kind::Pick { .. } | Kind::Own { .. } => Cause::Picked,
            Kind::Edit { block, .. } if decision(block) => Cause::Picked,
            Kind::Edit { .. } => Cause::Edited,
            Kind::Accept { suggestion, .. } => match doc.suggestion(suggestion) {
                Some((t, s)) => Cause::Accepted {
                    thread: t.id.clone(),
                    suggestion: s.id.clone(),
                },
                None => Cause::Edited,
            },
            Kind::Restore { version, .. } => Cause::Restored { version: *version },
            Kind::Undo { action, .. } => Cause::Undone {
                action: action.kind,
                event: action.id,
            },
            _ => Cause::Written,
        };
        Why {
            by: op.by.into(),
            cause,
            target,
            reasons,
        }
    }

    /// The whole document was written anew; nobody said by whom.
    pub fn replaced() -> Why {
        Why {
            by: Writer::Unknown,
            cause: Cause::Replaced,
            target: None,
            reasons: Vec::new(),
        }
    }
}

/// The file as it was read.
pub(super) struct Log {
    lines: Vec<Line>,
    /// Bytes of the file; 0 when there is none.
    size: usize,
    /// It ends with a line break: a new line may follow.
    whole: bool,
}

fn header() -> String {
    format!("{{\"folio_history\":{VERSION}}}")
}

impl Log {
    /// Refused for a file with another header: it is not folio's, or a newer folio's.
    pub fn read(paths: &Paths) -> Result<Log> {
        let path = paths.history();
        let raw = match fs::read(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                let why = format!("{} cannot be read: {e}", path.display());
                return Err(io::Error::new(e.kind(), why).into());
            }
        };
        let mut log = Log {
            lines: Vec::new(),
            size: raw.len(),
            whole: raw.ends_with(b"\n"),
        };
        if raw.is_empty() {
            return Ok(log);
        }
        let mut all = raw.split(|b| *b == b'\n');
        let first = all.next().unwrap_or_default();
        match serde_json::from_slice::<Header>(first) {
            Ok(h) if h.folio_history == VERSION => {}
            Ok(h) => return Err(unknown(&path, &format!("its version is {}", h.folio_history))),
            Err(e) => return Err(unknown(&path, &e.to_string())),
        }
        for raw in all.filter(|l| !l.is_empty()) {
            log.lines.push(Line {
                saved: serde_json::from_slice(raw).ok(),
                raw: raw.to_vec(),
            });
        }
        Ok(log)
    }

    fn all(&self) -> impl DoubleEndedIterator<Item = &Saved> {
        self.lines.iter().filter_map(|l| l.saved.as_ref())
    }

    fn of<'a>(&'a self, block: &'a str) -> impl DoubleEndedIterator<Item = &'a Saved> {
        self.all().filter(move |s| s.block == block)
    }

    /// The number of the last version; 0 before the first.
    pub fn last(&self) -> u64 {
        let known = self.all().map(|s| s.id).max().unwrap_or(0);
        // A line that does not read had a number too.
        known + self.lines.iter().rev().take_while(|l| l.saved.is_none()).count() as u64
    }

    pub fn version(&self, block: &str, id: u64) -> Option<Version> {
        self.of(block).find(|s| s.id == id).map(Saved::version)
    }

    /// The versions after number `id`, the oldest first.
    pub fn after(&self, id: u64) -> impl Iterator<Item = (&str, Version)> {
        let new = self.all().filter(move |s| s.id > id);
        new.map(|s| (s.block.as_str(), s.version()))
    }

    /// What `block` said when version `id` of the document was made. `Err`: it said something
    /// else than now, and that is not kept.
    pub fn at(&self, block: &str, id: u64) -> std::result::Result<Option<Passage>, ()> {
        if let Some(s) = self.of(block).rfind(|s| s.id <= id) {
            return s.words.clone().map(Some).ok_or(());
        }
        match self.of(block).next() {
            None => Ok(None),
            Some(first) if first.cause == Cause::First => first.words.clone().map(Some).ok_or(()),
            Some(_) => Err(()),
        }
    }

    pub fn block(&self, block: &str) -> BlockHistory {
        let readable = self.lines.iter().position(|l| l.saved.is_some());
        let before = readable.unwrap_or(self.lines.len()) as u64;
        let dropped = self.all().next().is_some_and(|s| s.id > before + 1);
        let from_the_start = |s: &Saved| s.cause == Cause::First;
        BlockHistory {
            versions: self.of(block).rev().map(Saved::version).collect(),
            dropped: dropped && !self.of(block).next().is_some_and(from_the_start),
            damaged: self.lines.iter().filter(|l| l.saved.is_none()).count(),
            unsaved: None,
        }
    }

    /// Adds versions and writes them. The oldest lines go when the file would be too long, each
    /// whole; a version too long for it stays without its words.
    fn add(&mut self, paths: &Paths, new: Vec<Saved>) -> Result<()> {
        if new.is_empty() {
            return Ok(());
        }
        let first = self.last() + 1;
        let mut added = Vec::new();
        for (id, mut s) in (first..).zip(new) {
            s.id = id;
            let mut raw = serde_json::to_vec(&s).map_err(io::Error::other)?;
            if raw.len() + header().len() + 2 > MOST {
                s.digest = s.words.take().as_ref().map(digest);
                raw = serde_json::to_vec(&s).map_err(io::Error::other)?;
            }
            added.push(Line { raw, saved: Some(s) });
        }
        let bytes = |lines: &[Line]| lines.iter().map(|l| l.raw.len() + 1).sum::<usize>();
        let grown = self.size + bytes(&added);
        let path = paths.history();
        if self.size > 0 && self.whole && grown <= MOST {
            let lossless = |l: &Line| String::from_utf8_lossy(&l.raw).into_owned();
            append(&path, &added.iter().map(lossless).collect::<Vec<_>>())?;
            self.size = grown;
            self.lines.extend(added);
            return Ok(());
        }
        let mut lines = std::mem::take(&mut self.lines);
        lines.extend(added);
        let mut size = header().len() + 1 + bytes(&lines);
        let mut gone = 0;
        while size > MOST && gone < lines.len() {
            size -= lines[gone].raw.len() + 1;
            gone += 1;
        }
        lines.drain(..gone);
        let mut out = header().into_bytes();
        out.push(b'\n');
        for l in &lines {
            out.extend_from_slice(&l.raw);
            out.push(b'\n');
        }
        write_atomic(&path, &out)?;
        *self = Log {
            lines,
            size,
            whole: true,
        };
        Ok(())
    }

    /// The words of a block before its first change, unless a version of it is kept.
    fn first(&self, b: &folio_core::Block, at: i64) -> Option<Saved> {
        if self.of(&b.id).next().is_some() {
            return None;
        }
        Some(saved(&b.id, at, b.author.into(), Cause::First, Passage::of(b)))
    }

    /// `block` says again what it said before the edits past folio that its history ends with. To
    /// find an edit does not change the base, so the base alone cannot tell this from folio's write.
    fn put_back(&self, block: &str, words: &Passage) -> bool {
        let mut known = self.of(block).rev().skip_while(|s| s.cause == Cause::Found);
        known.next().is_some_and(|s| s.says(words))
    }

    /// Keeps the versions `doc`, the file as it is, has past this log: found now. Where folio
    /// wrote the file last (`base`) the words are folio's, unless an edit past folio was only taken
    /// back ([`Log::put_back`]); else nobody said who wrote them.
    pub fn sync(&mut self, paths: &Paths, base: Option<&Document>, doc: &Document, now: i64) -> Result<()> {
        let mut new = Vec::new();
        for b in &doc.blocks {
            let words = Passage::of(b);
            let was = base.and_then(|d| d.block(&b.id));
            let ours = was.is_some_and(|w| Passage::of(w).reads_as(&words));
            match self.of(&b.id).next_back() {
                Some(last) if last.says(&words) => {}
                Some(_) if ours && !self.put_back(&b.id, &words) => {
                    new.push(saved(&b.id, now, b.author.into(), Cause::Late, words))
                }
                Some(_) => new.push(saved(&b.id, now, Writer::Unknown, Cause::Found, words)),
                None if ours => {}
                None => {
                    if let Some(was) = was {
                        new.extend(self.first(was, now));
                        new.push(saved(&b.id, now, Writer::Unknown, Cause::Found, words));
                    }
                }
            }
        }
        self.add(paths, new)
    }

    /// Keeps what a write made of `before`.
    pub fn record(
        &mut self,
        paths: &Paths,
        (before, after): (&Document, &Document),
        why: &Why,
        now: i64,
    ) -> Result<()> {
        let mut new = Vec::new();
        for b in &after.blocks {
            let words = Passage::of(b);
            let was = before.block(&b.id);
            if was.is_some_and(|w| Passage::of(w).reads_as(&words)) {
                continue;
            }
            match was {
                Some(was) => new.extend(self.first(was, now)),
                // A new document: its words are kept when they change, as of any other.
                None if why.cause == Cause::Replaced => match self.of(&b.id).next_back() {
                    Some(last) if !last.says(&words) => {}
                    _ => continue,
                },
                None => {}
            }
            let mut s = saved(&b.id, now, why.by, why.cause.clone(), words);
            if why.target.as_ref() == Some(&b.id) {
                s.reasons.clone_from(&why.reasons);
            }
            new.push(s);
        }
        self.add(paths, new)
    }
}

fn saved(block: &str, at: i64, by: Writer, cause: Cause, words: Passage) -> Saved {
    Saved {
        id: 0,
        block: block.to_string(),
        at,
        by,
        cause,
        reasons: Vec::new(),
        words: Some(words),
        digest: None,
    }
}

/// The document folio wrote last, when it reads.
pub(super) fn base(paths: &Paths) -> Option<Document> {
    let text = fs::read_to_string(paths.base()).ok()?;
    let p = folio_core::markdown::parse(&text);
    (p.folio && !p.has_errors()).then_some(p.doc)
}

/// Looks for changes made past folio, for a caller that holds the lock.
pub(super) fn look(paths: &Paths, doc: &Document, now: i64) -> Result<Log> {
    let mut log = Log::read(paths)?;
    log.sync(paths, base(paths).as_ref(), doc, now)?;
    Ok(log)
}

/// The versions of `block`, the newest first. A change made past folio gets its version here;
/// where that cannot be, the ones that read are given with the reason.
pub fn of_block(file: &DocFile, block: &str, now: i64) -> BlockHistory {
    let found = lock(file, now).and_then(|held| {
        let p = read(file)?;
        // Ordinary Markdown has no versions here: folio writes none of it.
        if p.has_errors() || p.ordinary() {
            return Log::read(held.paths());
        }
        look(held.paths(), &p.doc, now)
    });
    match found {
        Ok(log) => log.block(block),
        Err(e) => {
            let mut h = steady(file, Log::read).map(|l| l.block(block)).unwrap_or_default();
            h.unsaved = Some(e.to_string());
            h
        }
    }
}

/// The agent wrote it.
pub(super) fn agents(v: &Version) -> bool {
    v.by == Writer::from(Author::Agent)
}
