//! Where folio keeps things on this computer (SPEC §4): the folder of its own files (the
//! catalog, the state of each document and the agent the person may call for it), the person's
//! folder of documents, and the project of a path. The current folder never stands in for a
//! missing home, and folio's own files never go into a repository.

use std::fs;
use std::io;
use std::ops::Deref;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use super::binding::{Env, var};
use super::processes::{self, Scan};
use super::{HostError, Result};

/// Whose rule names the folder of folio's own files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Unix,
}

impl Platform {
    pub const HERE: Platform = if cfg!(target_os = "macos") {
        Platform::Mac
    } else {
        Platform::Unix
    };
}

/// The folders of one person on this computer.
#[derive(Clone, Debug)]
pub struct Home {
    dir: PathBuf,
    state: PathBuf,
    scan: Scan,
}

impl Home {
    /// From `HOME` and `XDG_STATE_HOME` of this process.
    pub fn from_env() -> Result<Home> {
        Home::of(&std::env::vars_os().collect())
    }

    /// From `HOME` and `XDG_STATE_HOME` in `env`.
    pub fn of(env: &Env) -> Result<Home> {
        let dir = var(env, "HOME").ok_or_else(|| HostError::Usage("HOME is not set".into()))?;
        Home::new(&dir, var(env, "XDG_STATE_HOME").as_deref(), Platform::HERE)
    }

    /// The home `dir` with this `XDG_STATE_HOME`. A folder for folio's own files that a
    /// repository holds is passed over; with no other one it is an error, before any write.
    pub fn new(dir: &Path, xdg_state: Option<&Path>, platform: Platform) -> Result<Home> {
        if !dir.is_absolute() {
            return Err(HostError::Usage(format!("HOME is not a full path: {}", dir.display())));
        }
        // As the XDG rules say, a relative path there does not count.
        let xdg = xdg_state.filter(|p| p.is_absolute()).map(|p| p.join("folio"));
        let own = match platform {
            Platform::Mac => dir.join("Library/Application Support/folio"),
            Platform::Unix => dir.join(".local/state/folio"),
        };
        let candidates = match platform {
            Platform::Mac => [Some(own), xdg],
            Platform::Unix => [xdg, Some(own)],
        };
        let mut unsafe_one = None;
        for state in candidates.into_iter().flatten() {
            let real = normalize(&state)?;
            match repository(&state).or_else(|| repository(&real)) {
                None => {
                    return Ok(Home {
                        dir: normalize(dir)?,
                        state: real,
                        scan: processes::running,
                    });
                }
                Some(repo) => unsafe_one = unsafe_one.or(Some((state, repo))),
            }
        }
        let (state, repo) = unsafe_one.expect("there is always a default folder");
        Err(HostError::Refused(format!(
            "folio's own files would go into the repository {} ({}); set XDG_STATE_HOME to a folder outside of any repository",
            repo.display(),
            state.display()
        )))
    }

    /// Another way to see the processes of this computer, for tests.
    pub fn with_processes(mut self, scan: Scan) -> Home {
        self.scan = scan;
        self
    }

    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// The folder of folio's own files.
    pub fn state(&self) -> &Path {
        &self.state
    }

    /// Where documents go outside of a project.
    pub fn documents(&self) -> PathBuf {
        self.dir.join("folio")
    }

    /// Where a new document goes when nobody says: the project's `.folio/`, or
    /// [`Home::documents`] when `from` is in no project.
    pub fn documents_for(&self, from: &Path) -> PathBuf {
        project(from).map_or_else(|| self.documents(), |p| p.join(".folio"))
    }

    pub(super) fn processes(&self) -> std::result::Result<Vec<processes::Process>, String> {
        (self.scan)()
    }

    /// The document at `file`, with its place among folio's own files.
    pub fn doc(&self, file: &Path) -> Result<DocFile> {
        let given = std::path::absolute(file)?;
        let file = normalize(file)?;
        let state = self.state.join("documents").join(key(&file));
        Ok(DocFile {
            file,
            given,
            state,
            home: self.clone(),
        })
    }
}

/// A document's file by its normalized full path, and the folder of its state.
#[derive(Clone, Debug)]
pub struct DocFile {
    file: PathBuf,
    given: PathBuf,
    state: PathBuf,
    home: Home,
}

impl DocFile {
    /// The folder with folio's files about this document ([`super::store`]).
    pub fn state(&self) -> &Path {
        &self.state
    }

    /// The private folder of the agent the person may call for it ([`super::binding`]). It is not
    /// in [`DocFile::state`]: a called agent's commands write there, and never here.
    pub(super) fn calls(&self) -> PathBuf {
        self.home.state.join("calls").join(key(&self.file))
    }

    /// The full path as it was given: a link stays in it. The same document by another name.
    pub fn given(&self) -> &Path {
        &self.given
    }

    pub fn home(&self) -> &Home {
        &self.home
    }
}

impl Deref for DocFile {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.file
    }
}

impl AsRef<Path> for DocFile {
    fn as_ref(&self) -> &Path {
        &self.file
    }
}

/// The name of a document's state folder: its whole path with the extension, hashed.
fn key(file: &Path) -> String {
    let hash = Sha256::digest(file.as_os_str().as_encoded_bytes());
    hash.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// The full path with links resolved. What does not exist (yet, or any more) keeps its name
/// under the nearest folder that does, so a deleted file has the path it had.
pub fn normalize(path: &Path) -> io::Result<PathBuf> {
    let full = std::path::absolute(path)?;
    if let Ok(real) = fs::canonicalize(&full) {
        return Ok(real);
    }
    let mut clean = PathBuf::new();
    for c in full.components() {
        match c {
            Component::ParentDir => {
                clean.pop();
            }
            Component::CurDir => {}
            c => clean.push(c),
        }
    }
    for dir in clean.ancestors().skip(1) {
        if let Ok(real) = fs::canonicalize(dir) {
            return Ok(real.join(clean.strip_prefix(dir).unwrap_or(&clean)));
        }
    }
    Ok(clean)
}

fn repository(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|d| is_git(&d.join(".git")) || d.join(".jj").exists())
        .map(Path::to_path_buf)
}

/// A `.git` folder counts only with a `HEAD`, as for git itself: some keep other files in a
/// `~/.git`. A worktree and a submodule have a file there.
fn is_git(git: &Path) -> bool {
    git.is_file() || git.join("HEAD").exists()
}

/// The project a folder is in: the nearest one up, itself too, with `.git` (a folder with a
/// `HEAD`, or the file of a worktree) or `.jj`.
pub fn project(dir: &Path) -> Option<PathBuf> {
    repository(dir)
}

/// Where the relative paths of a document start: its project, else its own folder.
pub fn files_root(file: &Path) -> Option<PathBuf> {
    let dir = file.parent()?;
    Some(project(dir).unwrap_or_else(|| dir.to_path_buf()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_start_from_the_nearest_project_of_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let plans = tmp.path().join("app/docs/plans");
        fs::create_dir_all(&plans).unwrap();
        fs::create_dir(tmp.path().join(".git")).unwrap();
        fs::write(tmp.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let file = plans.join("plan.md");
        assert_eq!(files_root(&file), Some(tmp.path().to_path_buf()));
        fs::create_dir(tmp.path().join("app/.jj")).unwrap();
        assert_eq!(
            files_root(&file),
            Some(tmp.path().join("app")),
            "not the nearest project"
        );
    }

    #[test]
    fn a_missing_file_keeps_the_path_it_had() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a/plan.md");
        fs::create_dir(tmp.path().join("a")).unwrap();
        fs::write(&file, "x").unwrap();
        let there = normalize(&file).unwrap();
        assert_eq!(normalize(&tmp.path().join("a/../a/./plan.md")).unwrap(), there);
        fs::remove_dir_all(tmp.path().join("a")).unwrap();
        assert_eq!(normalize(&file).unwrap(), there);
        assert_eq!(normalize(&tmp.path().join("b/../a/plan.md")).unwrap(), there);
    }
}
