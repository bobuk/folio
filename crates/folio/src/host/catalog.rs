//! The list of the person's documents on this computer (SPEC §4): `catalog.json` in folio's
//! own folder, changed whole under `catalog.lock`. It knows a document's path, what it was
//! called last and when it was opened; the rest of a [`Row`] is read from the document itself.
//! Nothing searches the disk: a document comes in when somebody uses it, or from the folders
//! new ones go to.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::home::{DocFile, Home, project};
use super::store::{lock_file, own_folder, write_atomic};
use super::{HostError, POLICY, Result, annotations, migration, read, status};

/// Which documents to list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Group {
    /// Not done yet, changed last first.
    Open,
    /// Every document, opened last first.
    #[default]
    Recent,
    /// Done, changed last first.
    Done,
}

/// What the catalog keeps of a document. In the file the one opened last is the last.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Entry {
    path: PathBuf,
    /// The title it had when somebody looked last, and its state and time.
    title: Option<String>,
    done: bool,
    modified: Option<i64>,
    /// When it was opened last; none when folio only found it.
    opened: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Catalog {
    documents: Vec<Entry>,
}

impl Catalog {
    fn file(home: &Home) -> PathBuf {
        home.state().join("catalog.json")
    }

    fn read(home: &Home) -> io::Result<Catalog> {
        match fs::read_to_string(Catalog::file(home)) {
            Ok(s) => serde_json::from_str(&s)
                .map_err(|e| io::Error::other(format!("{}: {e}", Catalog::file(home).display()))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Catalog::default()),
            Err(e) => Err(e),
        }
    }

    /// Changes the catalog under its lock; writes it only when it differs.
    fn change(home: &Home, f: impl FnOnce(&mut Catalog)) -> io::Result<()> {
        own_folder(home.state())?;
        let held = lock_file(&home.state().join("catalog.lock"))?;
        let mut c = Catalog::read(home)?;
        let before = c.clone();
        f(&mut c);
        if c != before {
            write_atomic(&Catalog::file(home), &serde_json::to_string_pretty(&c)?)?;
        }
        held.unlock()
    }

    fn entry(&mut self, path: &Path) -> Option<&mut Entry> {
        self.documents.iter_mut().find(|e| e.path == path)
    }
}

/// What a document's file says.
#[derive(Clone, Debug, Default)]
struct Facts {
    title: Option<String>,
    done: bool,
    waiting: usize,
    problem: Option<String>,
    /// Ordinary Markdown: it is a document only where somebody used it as one.
    ordinary: bool,
}

fn facts(path: &Path) -> Result<Facts> {
    let p = read(path)?;
    let title = p.doc.meta.title.clone().filter(|t| !t.trim().is_empty());
    Ok(Facts {
        title,
        done: p.doc.done(),
        waiting: p.doc.readiness(&POLICY).waiting.len(),
        problem: p
            .has_errors()
            .then(|| HostError::Check(path.to_path_buf(), Vec::new()).to_string()),
        ordinary: p.ordinary(),
    })
}

type Stamp = (SystemTime, u64);

fn stamp(path: &Path) -> io::Result<Stamp> {
    let m = fs::metadata(path)?;
    Ok((m.modified()?, m.len()))
}

fn seconds(at: SystemTime) -> i64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// `doc` was used: it is in the list from now on, and the documents beside it are found.
/// `opened`: somebody opened or made it then; only that moves it up among the recent ones.
pub fn used(doc: &DocFile, opened: Option<i64>) -> Result<()> {
    if doc.to_str().is_none() {
        return Err(HostError::Refused(format!(
            "{}: the list takes only paths in UTF-8",
            doc.display()
        )));
    }
    let facts = facts(doc)?;
    let modified = stamp(doc).ok().map(|(at, _)| seconds(at));
    Catalog::change(doc.home(), |c| {
        let at = c.documents.iter().position(|e| e.path == **doc);
        let mut e = at.map(|i| c.documents[i].clone()).unwrap_or_default();
        e.path = doc.to_path_buf();
        (e.title, e.done, e.modified) = (facts.title, facts.done, modified);
        match (at, opened) {
            (Some(i), None) => c.documents[i] = e,
            _ => {
                e.opened = opened.or(e.opened);
                if let Some(i) = at {
                    c.documents.remove(i);
                }
                c.documents.push(e);
            }
        }
    })?;
    discover(doc.home(), doc.parent())
}

/// The names 0.1.0 gave to conflict copies in `.folio/`: they read as documents.
fn is_copy(name: &str) -> bool {
    name.split_once(".conflict-")
        .is_some_and(|(_, at)| at.starts_with(|c: char| c.is_ascii_digit()))
}

/// The files that may be documents in the folders new ones go to: `.folio/` of the project
/// `from` is in, and the person's own folder.
fn candidates(home: &Home, from: Option<&Path>) -> Vec<PathBuf> {
    let project = from.and_then(project).map(|p| p.join(".folio"));
    let mut out: Vec<PathBuf> = project
        .into_iter()
        .chain([home.documents()])
        .filter_map(|d| fs::read_dir(d).ok())
        .flat_map(|d| d.flatten().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "md" || e == "markdown"))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| !is_copy(n)))
        .filter_map(|p| super::home::normalize(&p).ok())
        .filter(|p| p.to_str().is_some())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Puts the documents of the folders new ones go to into the list.
pub fn discover(home: &Home, from: Option<&Path>) -> Result<()> {
    add(home, &candidates(home, from))
}

fn add(home: &Home, found: &[PathBuf]) -> Result<()> {
    let known = Catalog::read(home)?;
    let mut new = Vec::new();
    for path in found.iter().filter(|p| !known.documents.iter().any(|e| e.path == **p)) {
        if let (Ok(f), Ok((at, _))) = (facts(path), stamp(path))
            && !f.ordinary
        {
            new.push(Entry {
                path: path.clone(),
                title: f.title,
                done: f.done,
                modified: Some(seconds(at)),
                opened: None,
            });
        }
    }
    if !new.is_empty() {
        Catalog::change(home, |c| {
            new.retain(|n| c.entry(&n.path).is_none());
            // Before the opened ones: nobody opened these.
            c.documents.splice(0..0, new);
        })?;
    }
    Ok(())
}

/// Takes a document off the list; the file and folio's files about it stay.
pub fn forget(home: &Home, path: &Path) -> Result<()> {
    Ok(Catalog::change(home, |c| c.documents.retain(|e| e.path != path))?)
}

/// A document in the list, as `folio list --json` prints it and the window draws it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    pub path: PathBuf,
    /// The title, or the file's name when it has none.
    pub title: String,
    pub done: bool,
    /// When the Markdown changed last, and when somebody opened it, in seconds since 1970.
    pub modified: Option<i64>,
    pub opened: Option<i64>,
    /// Decisions that wait for the person.
    pub waiting: usize,
    /// An agent reads its events now.
    pub listening: bool,
    /// The file is not there any more; the title, the state and the time are the last known.
    pub missing: bool,
    /// Why the document does not read as it should.
    pub problem: Option<String>,
    #[serde(skip)]
    order: SystemTime,
}

/// Reads the list again and again, each document only when its file changed.
pub struct Lister {
    home: Home,
    /// Where the person is: the project whose documents are found.
    from: Option<PathBuf>,
    read: HashMap<PathBuf, (Stamp, Option<Stamp>, Facts)>,
    /// Files in the folders new documents go to, as they were when they were looked at.
    looked: HashMap<PathBuf, Stamp>,
}

impl Lister {
    pub fn new(home: &Home, from: Option<&Path>) -> Lister {
        Lister {
            home: home.clone(),
            from: from.map(Path::to_path_buf),
            read: HashMap::new(),
            looked: HashMap::new(),
        }
    }

    pub fn home(&self) -> &Home {
        &self.home
    }

    /// The documents of `group` whose title has `search` in it, in the group's order, at `now`.
    pub fn rows(&mut self, group: Group, search: &str, now: i64) -> Result<Vec<Row>> {
        self.find()?;
        let entries = Catalog::read(&self.home)?.documents;
        // The one opened last first; the sorts below keep that order for the same time.
        let mut rows: Vec<Row> = entries.iter().rev().map(|e| self.row(e, now)).collect();
        self.remember(&entries, &rows);
        match group {
            Group::Recent => {
                // Those nobody opened come last, by their change.
                let changed = |r: &Row| r.opened.is_none().then_some(r.order);
                rows.sort_by(|a, b| b.opened.cmp(&a.opened).then_with(|| changed(b).cmp(&changed(a))));
            }
            Group::Open | Group::Done => {
                rows.retain(|r| r.done == (group == Group::Done));
                rows.sort_by_key(|r| std::cmp::Reverse(r.order));
            }
        }
        let search = search.trim().to_lowercase();
        rows.retain(|r| r.title.to_lowercase().contains(&search));
        Ok(rows)
    }

    /// Finds new documents; looks into a file again only when it changed.
    fn find(&mut self) -> Result<()> {
        let mut new = Vec::new();
        for path in candidates(&self.home, self.from.as_deref()) {
            if let Ok(at) = stamp(&path)
                && self.looked.insert(path.clone(), at) != Some(at)
            {
                new.push(path);
            }
        }
        add(&self.home, &new)
    }

    fn row(&mut self, e: &Entry, now: i64) -> Row {
        let read = stamp(&e.path).map_err(HostError::from).and_then(|at| {
            let said = stamp(&annotations::path(&e.path)).ok();
            let old = self.read.get(&e.path).filter(|(s, a, _)| (*s, *a) == (at, said));
            let facts = match old {
                Some((_, _, f)) => f.clone(),
                None => facts(&e.path)?,
            };
            self.read.insert(e.path.clone(), (at, said, facts.clone()));
            Ok((at, facts))
        });
        let name = || e.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let last = UNIX_EPOCH + std::time::Duration::from_secs(e.modified.unwrap_or(0).max(0) as u64);
        let mut row = Row {
            path: e.path.clone(),
            title: e.title.clone().unwrap_or_else(name),
            done: e.done,
            modified: e.modified,
            opened: e.opened,
            waiting: 0,
            listening: false,
            missing: false,
            problem: None,
            order: last,
        };
        match read {
            Ok(((at, _), f)) => {
                row.title = f.title.unwrap_or_else(name);
                (row.done, row.waiting, row.problem) = (f.done, f.waiting, f.problem);
                (row.modified, row.order) = (Some(seconds(at)), at);
                let status = self.home.doc(&e.path).map(|d| status::of(&d));
                row.listening = status.is_ok_and(|s| s.listening(now));
            }
            Err(HostError::Missing(_)) => row.missing = true,
            Err(HostError::Io(e)) if gone(&e) => row.missing = true,
            Err(e) => {
                if let Ok((at, _)) = stamp(&row.path) {
                    (row.modified, row.order) = (Some(seconds(at)), at);
                }
                row.problem = Some(e.to_string());
            }
        }
        row
    }

    /// Keeps the titles, states and times that are read now, for when a file is gone.
    fn remember(&self, entries: &[Entry], rows: &[Row]) {
        let news: Vec<(&Row, Option<&String>)> = rows
            .iter()
            .filter(|r| !r.missing)
            .filter_map(|r| Some((r, self.read.get(&r.path)?.2.title.as_ref())))
            .filter(|(r, title)| {
                let old = entries.iter().find(|e| e.path == r.path);
                old.is_some_and(|e| (e.title.as_ref(), e.done, e.modified) != (*title, r.done, r.modified))
            })
            .collect();
        if news.is_empty() {
            return;
        }
        // The list shows the same without it.
        let _ = Catalog::change(&self.home, |c| {
            for (r, title) in news {
                if let Some(e) = c.entry(&r.path) {
                    (e.title, e.done, e.modified) = (title.cloned(), r.done, r.modified);
                }
            }
        });
    }
}

fn gone(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
}

/// A time as the list shows it, in the zone of this computer.
pub fn local_time(at: i64) -> String {
    jiff::Timestamp::from_second(at)
        .map(|t| t.to_zoned(jiff::tz::TimeZone::system()))
        .map(|t| t.strftime("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

/// The most characters of a title in a file's name.
const NAME: usize = 60;

/// A title as a file's name without an extension: letters and digits of any language, the
/// rest as `-`; `plan` when nothing is left.
fn file_name(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars().take(NAME * 4) {
        // An accent that stands apart from its letter (`и` + U+0306) goes with it.
        if c.is_alphanumeric() || (!out.is_empty() && ('\u{300}'..='\u{36f}').contains(&c)) {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let short: String = out.chars().take(NAME).collect();
    match short.trim_matches('-') {
        "" => "plan".into(),
        name => name.into(),
    }
}

/// Makes a new document in the folder for them, named by its title, with the first number
/// nobody has. A name whose document is gone but has a history is not free either.
pub fn create(home: &Home, from: &Path, title: Option<&str>, text: &str) -> Result<DocFile> {
    let dir = home.documents_for(from);
    let name = file_name(title.unwrap_or_default());
    for n in 1.. {
        let number = if n == 1 { String::new() } else { format!("-{n}") };
        let doc = home.doc(&dir.join(format!("{name}{number}.md")))?;
        let free = !doc.exists() && !doc.state().exists() && !migration::found(&doc);
        if free && super::create(&doc, text)? {
            return Ok(doc);
        }
    }
    unreachable!("the numbers do not end")
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("Offline mode", "offline-mode")]
    #[case("План: перенос / шаг 2", "план-перенос-шаг-2")]
    #[case("../../etc/passwd", "etc-passwd")]
    #[case("  .hidden. ", "hidden")]
    #[case("a\0b\nc", "a-b-c")]
    #[case("???", "plan")]
    #[case("", "plan")]
    fn a_title_makes_a_safe_file_name(#[case] title: &str, #[case] want: &str) {
        assert_eq!(file_name(title), want);
    }

    #[test]
    fn a_long_title_makes_a_name_every_file_system_takes() {
        let name = file_name(&"Ж".repeat(500));
        assert_eq!(name.chars().count(), NAME);
        assert!(name.len() < 200);
    }

    #[test]
    fn a_conflict_copy_of_an_older_folio_is_no_document() {
        assert!(is_copy("plan.conflict-19700101T000000Z.md"));
        assert!(!is_copy("conflict-of-names.md") && !is_copy("plan.conflict-rules.md"));
    }
}
