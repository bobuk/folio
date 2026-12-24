//! Files of the file host (SPEC §4): the document, its lock `<file>.lock`, and the folder
//! `.folio/` next to it with `<name>.base`, `<name>.events`, `<name>.history`, `<name>.status.json`, conflict
//! files, `<file>.unfinished.json`, `<file>.changes.json` and `<file>.tasks.json`. Every write is a
//! temp file, fsync, rename.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The paths that belong to one document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub file: PathBuf,
    /// `.folio/` next to the file.
    pub dir: PathBuf,
    /// The file's name without its extension.
    pub name: String,
}

impl Paths {
    pub fn of(file: &Path) -> Paths {
        let file = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
        let parent = file.parent().map(Path::to_path_buf).unwrap_or_default();
        let name = file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "document".into());
        Paths {
            dir: parent.join(".folio"),
            file,
            name,
        }
    }

    pub fn lock(&self) -> PathBuf {
        let mut p = self.file.clone().into_os_string();
        p.push(".lock");
        PathBuf::from(p)
    }

    fn inside(&self, suffix: &str) -> PathBuf {
        self.dir.join(format!("{}{suffix}", self.name))
    }

    pub fn base(&self) -> PathBuf {
        self.inside(".base")
    }

    pub fn events(&self) -> PathBuf {
        self.inside(".events")
    }

    /// The versions of its blocks ([`super::history`]).
    pub fn history(&self) -> PathBuf {
        self.inside(".history")
    }

    pub fn status(&self) -> PathBuf {
        self.inside(".status.json")
    }

    /// What the person typed in the window and did not send. It has the file's whole name:
    /// `plan.md` and `plan.txt` never share it.
    pub fn unfinished(&self) -> PathBuf {
        self.whole(".unfinished.json")
    }

    /// What the agent changed since the person read it; by the file's whole name too.
    pub fn changes(&self) -> PathBuf {
        self.whole(".changes.json")
    }

    fn whole(&self, suffix: &str) -> PathBuf {
        let mut n = self.file.file_name().unwrap_or_default().to_os_string();
        n.push(suffix);
        self.dir.join(n)
    }

    /// The person's edits of the document's tasks, and what came of each send.
    pub fn tasks(&self) -> PathBuf {
        self.whole(".tasks.json")
    }

    /// Held for as long as the tasks are being sent.
    pub fn sending(&self) -> PathBuf {
        self.whole(".tasks.lock")
    }

    /// A new conflict file for `now` (seconds since 1970).
    pub fn conflict(&self, now: i64) -> PathBuf {
        let at = jiff::Timestamp::from_second(now)
            .map(|t| t.strftime("%Y%m%dT%H%M%SZ").to_string())
            .unwrap_or_else(|_| now.to_string());
        let mut p = self.inside(&format!(".conflict-{at}.md"));
        let mut n = 2;
        while p.exists() {
            p = self.inside(&format!(".conflict-{at}-{n}.md"));
            n += 1;
        }
        p
    }

    /// Conflict files of this document, newest last.
    pub fn conflicts(&self) -> Vec<PathBuf> {
        let prefix = format!("{}.conflict-", self.name);
        let mut out: Vec<PathBuf> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix)))
            .collect();
        out.sort();
        out
    }
}

/// The exclusive lock of a document, held until dropped. The lock file stays: removing it
/// would let two writers lock two different files.
pub struct Lock(File);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub fn lock(paths: &Paths) -> io::Result<Lock> {
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(paths.lock())?;
    f.lock()?;
    Ok(Lock(f))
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
    let text = text.as_ref();
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    let (first, rest) = text.split_at(text.len() / 2);
    tmp.write_all(first)?;
    go_on(Step::Half)?;
    tmp.write_all(rest)?;
    tmp.as_file().sync_all()?;
    go_on(Step::Synced)?;
    match fs::metadata(path) {
        Ok(meta) => fs::set_permissions(tmp.path(), meta.permissions())?,
        Err(_) => new_file_mode(tmp.path())?,
    }
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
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

/// Makes `dir` and the folders above it that are missing, for the user alone.
pub fn private_dir(dir: &Path) -> io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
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

/// Adds `.folio/` to the `.gitignore` at the root of the git repository holding `file`,
/// when that `.gitignore` is there and does not ignore it yet. Returns the file changed.
pub fn ignore_folio_dir(file: &Path) -> io::Result<Option<PathBuf>> {
    let file = std::path::absolute(file)?;
    let Some(root) = file.ancestors().skip(1).find(|d| d.join(".git").exists()) else {
        return Ok(None);
    };
    let ignore = root.join(".gitignore");
    let Ok(text) = fs::read_to_string(&ignore) else {
        return Ok(None);
    };
    if text
        .lines()
        .any(|l| matches!(l.trim(), ".folio" | ".folio/" | "/.folio/" | "**/.folio/"))
    {
        return Ok(None);
    }
    let mut add = String::new();
    if !text.is_empty() && !text.ends_with('\n') {
        add.push('\n');
    }
    add.push_str(".folio/\n");
    OpenOptions::new()
        .append(true)
        .open(&ignore)?
        .write_all(add.as_bytes())?;
    Ok(Some(ignore))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_sit_next_to_the_file() {
        let p = Paths::of(Path::new("/x/plan.md"));
        assert_eq!(p.lock(), PathBuf::from("/x/plan.md.lock"));
        assert_eq!(p.base(), PathBuf::from("/x/.folio/plan.base"));
        assert_eq!(p.events(), PathBuf::from("/x/.folio/plan.events"));
        assert_eq!(p.unfinished(), PathBuf::from("/x/.folio/plan.md.unfinished.json"));
        assert!(p.conflict(0).ends_with(".folio/plan.conflict-19700101T000000Z.md"));
    }

    #[test]
    fn writes_are_whole_and_the_gitignore_learns_folio_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(root.join(".gitignore"), "/target").unwrap();
        let file = root.join("docs/plan.md");
        write_atomic(&file, "one").unwrap();
        write_atomic(&file, "two").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "two");
        assert_eq!(ignore_folio_dir(&file).unwrap(), Some(root.join(".gitignore")));
        assert_eq!(ignore_folio_dir(&file).unwrap(), None);
        assert_eq!(
            fs::read_to_string(root.join(".gitignore")).unwrap(),
            "/target\n.folio/\n"
        );
    }
}
