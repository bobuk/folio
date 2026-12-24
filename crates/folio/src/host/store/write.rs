//! Writing a file whole, or privately, or at its end.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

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
