//! Files of the file host (SPEC §4): the document, and folio's own files about it in the
//! document's folder among folio's own files ([`DocFile::state`]): `lock`, the service files
//! ([`Service`]), conflict copies and `record.json`. Every write is a temp file, fsync, rename.
//!
//! An older folio keeps them next to the document. While one still uses them they stay the only
//! ones in use there, for everyone; [`super::migration`] says when they move. So the paths are
//! never kept: [`Paths::of`] says where the files are now, [`lock`] holds them there.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::home::DocFile;
use super::{Result, migration, processes};

/// A file folio keeps about a document beside the Markdown. [`Paths::place`] alone says where
/// each one is, and [`super::migration`] moves every one of [`Service::ALL`]: a new kind of
/// file is a new name here, and the compiler asks how two versions of it come together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    /// folio's last write of the document, for the three-way merge.
    Base,
    /// What the agent does.
    Status,
    /// What the person typed in the window and did not send.
    Unfinished,
    /// What the agent changed since the person read it.
    Changes,
    /// The person's edits of the document's tasks, and what came of each send.
    Tasks,
    /// The versions of its blocks.
    History,
    /// The event log. The last one: a move that was broken off is told by it.
    Events,
}

impl Service {
    pub const ALL: [Service; 7] = [
        Service::Base,
        Service::Status,
        Service::Unfinished,
        Service::Changes,
        Service::Tasks,
        Service::History,
        Service::Events,
    ];

    /// The name in folio's own folder.
    pub fn name(self) -> &'static str {
        match self {
            Service::Base => "base",
            Service::Status => "status.json",
            Service::Unfinished => "unfinished.json",
            Service::Changes => "changes.json",
            Service::Tasks => "tasks.json",
            Service::History => "history",
            Service::Events => "events",
        }
    }

    /// Next to the document `plan.md` and `plan.txt` have one file of this kind for both: it
    /// begins with the stem, not with the whole name.
    pub(super) fn by_stem(self) -> bool {
        matches!(
            self,
            Service::Base | Service::Status | Service::History | Service::Events
        )
    }
}

/// The paths that belong to one document, where they are in use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub file: PathBuf,
    /// The folder of the files below.
    pub dir: PathBuf,
    /// What their names begin with: nothing in folio's own folder, `<stem>.` next to the file.
    prefix: String,
    lock: PathBuf,
}

impl Paths {
    /// Where the files are in use now. Only a [`Lock`] keeps them there.
    pub fn of(doc: &DocFile) -> Paths {
        match Record::read(doc).store {
            Some(Store::Own) => Paths::own(doc),
            Some(Store::Adjacent) => Paths::adjacent(doc),
            None if migration::found(doc) && !super::annotations::ordinary(doc) => Paths::adjacent(doc),
            None => Paths::own(doc),
        }
    }

    /// In folio's own folder.
    pub fn own(doc: &DocFile) -> Paths {
        Paths {
            file: doc.to_path_buf(),
            dir: doc.state().to_path_buf(),
            prefix: String::new(),
            lock: doc.state().join("lock"),
        }
    }

    /// Next to the document, as folio 0.1.0 has them: `<file>.lock` and `.folio/<stem>.*`.
    pub fn adjacent(doc: &DocFile) -> Paths {
        let mut lock = doc.as_os_str().to_os_string();
        lock.push(".lock");
        let stem = doc.file_stem().unwrap_or_default().to_string_lossy();
        Paths {
            file: doc.to_path_buf(),
            dir: doc.parent().unwrap_or(Path::new("/")).join(".folio"),
            prefix: format!("{stem}."),
            lock: PathBuf::from(lock),
        }
    }

    pub fn is_adjacent(&self) -> bool {
        !self.prefix.is_empty()
    }

    pub fn lock(&self) -> PathBuf {
        self.lock.clone()
    }

    /// Where a service file of this document is.
    pub fn place(&self, file: Service) -> PathBuf {
        match file.by_stem() {
            true => self.inside(file.name()),
            false => self.alone(file.name()),
        }
    }

    /// Next to the document it begins with the file's whole name: `plan.md` and `plan.txt` never
    /// share it.
    fn alone(&self, name: &str) -> PathBuf {
        if !self.is_adjacent() {
            return self.inside(name);
        }
        let mut n = self.file.file_name().unwrap_or_default().to_os_string();
        n.push(format!(".{name}"));
        self.dir.join(n)
    }

    /// A file by its name in folio's own folder: a conflict copy, or a folder kept aside.
    pub(super) fn inside(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{}{name}", self.prefix))
    }

    /// The name of a file of this document without the prefix.
    pub(super) fn name_of(&self, path: &Path) -> Option<String> {
        let name = path.file_name()?.to_str()?;
        name.strip_prefix(&self.prefix).map(str::to_string)
    }

    pub fn base(&self) -> PathBuf {
        self.place(Service::Base)
    }

    pub fn events(&self) -> PathBuf {
        self.place(Service::Events)
    }

    pub fn history(&self) -> PathBuf {
        self.place(Service::History)
    }

    pub fn status(&self) -> PathBuf {
        self.place(Service::Status)
    }

    pub fn unfinished(&self) -> PathBuf {
        self.place(Service::Unfinished)
    }

    pub fn changes(&self) -> PathBuf {
        self.place(Service::Changes)
    }

    pub fn tasks(&self) -> PathBuf {
        self.place(Service::Tasks)
    }

    /// What is said about ordinary Markdown: always beside it ([`super::annotations`]).
    pub fn annotations(&self) -> PathBuf {
        super::annotations::path(&self.file)
    }

    /// Held for as long as the tasks are being sent.
    pub fn sending(&self) -> PathBuf {
        self.alone("tasks.lock")
    }

    /// A new conflict file for `now` (seconds since 1970).
    pub fn conflict(&self, now: i64) -> PathBuf {
        let at = stamp(now);
        self.free(|n| format!("conflict-{at}{n}.md"))
    }

    /// The first name nothing has: with "", "-2", "-3"…
    pub(super) fn free(&self, name: impl Fn(&str) -> String) -> PathBuf {
        let mut p = self.inside(&name(""));
        let mut n = 2;
        while p.exists() {
            p = self.inside(&name(&format!("-{n}")));
            n += 1;
        }
        p
    }

    /// Conflict files of this document, newest last.
    pub fn conflicts(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| self.name_of(p).is_some_and(|n| n.starts_with("conflict-")))
            .collect();
        out.sort();
        out
    }
}

/// `now` as a part of a file name.
pub(super) fn stamp(now: i64) -> String {
    jiff::Timestamp::from_second(now)
        .map(|t| t.strftime("%Y%m%dT%H%M%SZ").to_string())
        .unwrap_or_else(|_| now.to_string())
}

/// Reads with `f` where the files are in use; again when they moved meanwhile.
pub fn steady<T>(doc: &DocFile, f: impl Fn(&Paths) -> T) -> T {
    loop {
        let paths = Paths::of(doc);
        let out = f(&paths);
        if Paths::of(doc) == paths {
            return out;
        }
    }
}

/// What a person should hear about where the document's files are, in simple English: why
/// they do not move, and, once, where a history that went another way is kept.
pub fn notes(doc: &DocFile, now: i64) -> Result<Vec<String>> {
    let mut record = Record::read(doc);
    let new = record.divergent.len() > record.told;
    if new {
        let _held = lock(doc, now)?;
        record = Record::read(doc);
        let mut told = record.clone();
        told.told = told.divergent.len();
        told.write(doc)?;
    }
    let file = doc.display();
    let why = record.why.as_ref().map(|why| match record.store {
        Some(Store::Own) => format!(
            "the files an older folio wrote next to {file} wait to be taken over: {why}. Close it and use this version for the document"
        ),
        _ => format!("folio's files stay next to {file} for now: {why}. They move at a later command"),
    });
    let kept = record.kept(doc).into_iter().skip(record.told).map(|d| {
        format!(
            "two versions of folio went on apart with {file}; what is not in use is kept in {}",
            d.display()
        )
    });
    Ok(why.into_iter().chain(kept).collect())
}

/// Whose files are in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Store {
    /// Folio's own folder.
    Own,
    /// Next to the document, while an older folio may use them.
    Adjacent,
}

/// `record.json` in the document's own folder: which document it is and which files are in
/// use. Written under the document's own lock; writing it with [`Store::Own`] is the switch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// For a person who looks into the folder.
    pub path: String,
    pub store: Option<Store>,
    /// Why the files next to the document stay there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The files next to the document as this version left them, and when an older one wrote
    /// them last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) left: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) used: Option<i64>,
    /// The files taken from there, by name, with their hashes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) taken: BTreeMap<String, String>,
    /// Folders in this one with files that went another way than the ones in use.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub divergent: Vec<String>,
    /// How many of them the person heard of.
    #[serde(skip_serializing_if = "is_zero")]
    told: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Record {
    fn at(doc: &DocFile) -> PathBuf {
        doc.state().join("record.json")
    }

    pub fn read(doc: &DocFile) -> Record {
        fs::read_to_string(Record::at(doc))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub(super) fn write(&mut self, doc: &DocFile) -> io::Result<()> {
        self.path = doc.to_string_lossy().into_owned();
        if *self == Record::read(doc) {
            return Ok(());
        }
        write_atomic(&Record::at(doc), &serde_json::to_string_pretty(self)?)
    }

    /// The kept folders of [`Record::divergent`], as full paths.
    pub fn kept(&self, doc: &DocFile) -> Vec<PathBuf> {
        self.divergent.iter().map(|d| doc.state().join(d)).collect()
    }
}

/// The exclusive lock of a document, held until dropped, with the paths in use under it. The
/// own lock file stays: removing it would let two writers lock two different files.
pub struct Lock {
    doc: DocFile,
    paths: Paths,
    /// `<file>.lock`, for an older folio.
    adjacent: Option<File>,
    own: File,
}

impl Lock {
    pub fn doc(&self) -> &DocFile {
        &self.doc
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if self.paths.is_adjacent() {
            migration::leave(&self.doc);
        }
        if let Some(f) = &self.adjacent {
            let _ = f.unlock();
        }
        let _ = self.own.unlock();
    }
}

pub(super) fn lock_file(path: &Path) -> io::Result<File> {
    let f = OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    f.lock()?;
    Ok(f)
}

/// Makes `dir` and the folders above it that are missing, for the person alone: discussions, and
/// what they allowed, are in it.
pub(super) fn own_folder(dir: &Path) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
}

/// Takes the document's lock at `now`. Files an older folio left next to the document move
/// first when nobody uses them any more; else this lock holds theirs too.
pub fn lock(doc: &DocFile, now: i64) -> Result<Lock> {
    hold(doc, now, false)
}

/// [`lock`] for a write at each key press: files that stay next to the document for now stay
/// there with no look at who runs, since that asks the system for every process.
#[cfg(feature = "window")]
pub(super) fn lock_as_it_is(doc: &DocFile, now: i64) -> Result<Lock> {
    hold(doc, now, true)
}

fn hold(doc: &DocFile, now: i64, as_it_is: bool) -> Result<Lock> {
    own_folder(doc.state())?;
    // The sandbox of a called agent keeps the mark from its commands. Without one the others take
    // this process for an older folio and move nothing.
    let _ = processes::register(doc.home().state());
    let own = lock_file(&Paths::own(doc).lock())?;
    let (paths, adjacent) = migration::settle(doc, now, as_it_is)?;
    Ok(Lock {
        doc: doc.clone(),
        paths,
        adjacent,
        own,
    })
}

/// How far a write is; a test fails it there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Half of the text is in the temp file.
    Half,
    /// All of it is on the disk, not yet under its name.
    Synced,
}

/// What a test does at a step of a write: an error ends the write there.
pub type Fault = std::sync::Arc<dyn Fn(Step) -> io::Result<()> + Send + Sync>;

/// Writes `text` to `path` whole: a temp file next to it, fsync, rename. The file keeps
/// its permissions.
pub fn write_atomic(path: &Path, text: impl AsRef<[u8]>) -> io::Result<()> {
    write_atomic_by(path, text, &|_| Ok(()))
}

/// [`write_atomic`] that asks `go_on` at each step; its error ends the write there.
pub fn write_atomic_by(path: &Path, text: impl AsRef<[u8]>, go_on: &dyn Fn(Step) -> io::Result<()>) -> io::Result<()> {
    let tmp = whole(path, text.as_ref(), go_on)?;
    match fs::metadata(path) {
        Ok(meta) => fs::set_permissions(tmp.path(), meta.permissions())?,
        Err(_) => new_file_mode(tmp.path())?,
    }
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Writes `text` to a new file, whole; false when something is there already.
pub fn write_new(path: &Path, text: &str) -> io::Result<bool> {
    let tmp = whole(path, text.as_bytes(), &|_| Ok(()))?;
    new_file_mode(tmp.path())?;
    match tmp.persist_noclobber(path) {
        Ok(_) => Ok(true),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e.error),
    }
}

/// A temp file next to `path` with these bytes, on the disk.
fn whole(path: &Path, bytes: &[u8], go_on: &dyn Fn(Step) -> io::Result<()>) -> io::Result<tempfile::NamedTempFile> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    let (first, rest) = bytes.split_at(bytes.len() / 2);
    tmp.write_all(first)?;
    go_on(Step::Half)?;
    tmp.write_all(rest)?;
    tmp.as_file().sync_all()?;
    go_on(Step::Synced)?;
    Ok(tmp)
}

/// A new file reads like one an editor makes (`rw-r--r--`), not like a temp file.
#[cfg(unix)]
fn new_file_mode(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o644))
}

#[cfg(not(unix))]
fn new_file_mode(_: &Path) -> io::Result<()> {
    Ok(())
}

/// Writes `text` whole to `path` in a private folder: only the user reads it.
pub fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    // A temp file is `rw-------` from the start, and stays so under its name.
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(text.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Reads a small private file: `None` when there is none. One that is no plain file, belongs to
/// somebody else or that others may write is refused: its words are not the user's.
pub fn read_private(path: &Path) -> io::Result<Option<String>> {
    const MOST: u64 = 256 * 1024;
    let meta = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let folder = fs::symlink_metadata(path.parent().unwrap_or(Path::new(".")))?;
    let refused = |why: &str| Err(io::Error::new(io::ErrorKind::PermissionDenied, why));
    if !meta.is_file() || !folder.is_dir() {
        return refused("not a plain file in a plain folder");
    }
    if !(ours(&meta) && ours(&folder)) {
        return refused("somebody else owns it or may write it");
    }
    if meta.len() > MOST {
        return refused("too long");
    }
    fs::read_to_string(path).map(Some)
}

#[cfg(unix)]
fn ours(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.uid() == rustix::process::geteuid().as_raw() && meta.mode() & 0o022 == 0
}

#[cfg(not(unix))]
fn ours(_: &fs::Metadata) -> bool {
    true
}

/// Appends lines to a file (the event log).
pub fn append(path: &Path, lines: &[String]) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    let mut text = lines.join("\n");
    text.push('\n');
    f.write_all(text.as_bytes())?;
    f.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Home;
    use crate::host::home::Platform;

    #[test]
    fn folios_own_files_sit_in_its_own_folder_by_the_whole_path() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::new(tmp.path(), None, Platform::Unix).unwrap();
        let of = |f: &str| Paths::of(&home.doc(&tmp.path().join(f)).unwrap());
        let p = of("x/plan.md");
        assert!(p.dir.starts_with(home.state().join("documents")));
        assert_eq!(p.base(), p.dir.join("base"));
        assert!(p.conflict(0).ends_with("conflict-19700101T000000Z.md"));
        assert_eq!(of("x/../x/plan.md"), p, "the same file by another path");
        for other in ["x/plan.txt", "y/plan.md", "x/plan"] {
            assert_ne!(of(other).dir, p.dir, "{other}");
        }
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0, "names write nothing");
    }

    #[test]
    fn writes_are_whole_and_a_new_file_takes_nobodys_place() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("docs/plan.md");
        assert!(write_new(&file, "one").unwrap());
        assert!(!write_new(&file, "other").unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "one");
        write_atomic(&file, "two").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "two");
        assert_eq!(fs::read_dir(dir.path().join("docs")).unwrap().count(), 1);
    }
}
