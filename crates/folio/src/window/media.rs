//! The images of the document for its window (SPEC §7): only files of the project the document is
//! in ([`files_root`]). An address is followed one part at a time, links too, and a part outside
//! the project ends it before anything is asked about it. Nothing here goes to the network.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use folio_ui::{ImageFile, ImageFiles, Reason, local_image};

use super::files_root;

/// The most links one address may go through.
const LINKS: usize = 40;

/// What stands at a path; a link is not followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Its length and its stamp: another number once it changed.
    File {
        len: u64,
        stamp: u64,
    },
    Folder,
    Link,
    /// A device, a pipe: never opened.
    Other,
}

/// The file system as far as images need it: a test sees every path that is touched.
pub trait Disk: Send + Sync {
    fn look(&self, path: &Path) -> io::Result<Kind>;
    fn read_link(&self, path: &Path) -> io::Result<PathBuf>;
    /// At most `limit` bytes of the file.
    fn read(&self, path: &Path, limit: u64) -> io::Result<Vec<u8>>;
}

/// The real file system.
pub struct RealDisk;

impl Disk for RealDisk {
    fn look(&self, path: &Path) -> io::Result<Kind> {
        let m = std::fs::symlink_metadata(path)?;
        let t = m.file_type();
        Ok(match () {
            () if t.is_symlink() => Kind::Link,
            () if t.is_dir() => Kind::Folder,
            () if t.is_file() => Kind::File {
                len: m.len(),
                stamp: stamp(&m),
            },
            () => Kind::Other,
        })
    }

    fn read_link(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::read_link(path)
    }

    fn read(&self, path: &Path, limit: u64) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        std::fs::File::open(path)?.take(limit).read_to_end(&mut out)?;
        Ok(out)
    }
}

/// A number for the file as it is now: its time, its length and, where there is one, its inode (a
/// new file put in its place within one tick of the clock is another file).
fn stamp(m: &std::fs::Metadata) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    let at = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    (at, m.len()).hash(&mut h);
    #[cfg(unix)]
    std::os::unix::fs::MetadataExt::ino(m).hash(&mut h);
    h.finish()
}

/// The images of one document.
pub struct ProjectImages {
    /// The document's folder and its project, as real paths; `None`: the folder is not there.
    at: Option<(PathBuf, PathBuf)>,
    disk: Arc<dyn Disk>,
}

impl ProjectImages {
    pub fn of(document: &Path) -> ProjectImages {
        ProjectImages::over(document, Arc::new(RealDisk))
    }

    /// [`ProjectImages::of`] on a disk of the test's own.
    pub fn over(document: &Path, disk: Arc<dyn Disk>) -> ProjectImages {
        let folder = document.parent().map(|p| match p.as_os_str().is_empty() {
            true => Path::new("."),
            false => p,
        });
        let dir = folder.and_then(|p| std::fs::canonicalize(p).ok());
        let at = dir.and_then(|dir| {
            let root = files_root(&dir.join(document.file_name()?))?;
            Some((dir, root))
        });
        ProjectImages { at, disk }
    }

    /// The real path of the file `address` names, its length and stamp.
    fn find(&self, address: &str) -> Result<(PathBuf, u64, u64), Reason> {
        let path = local_image(address)?;
        let (dir, root) = self.at.as_ref().ok_or(Reason::ImageMissing)?;
        let mut at = dir.clone();
        let mut rest = parts(Path::new(&path));
        let mut kind = Kind::Folder;
        let mut links = 0;
        while let Some(part) = rest.pop_front() {
            match part {
                Part::Root(to) => {
                    (at, kind) = (to, Kind::Folder);
                    continue;
                }
                Part::Up => {
                    // Above the root of the disk there is nothing else.
                    at.pop();
                    kind = Kind::Folder;
                    continue;
                }
                Part::Name(name) => at.push(name),
            }
            if !at.starts_with(root) {
                // The way to the project from above goes on; its folders are real ones.
                if root.starts_with(&at) {
                    continue;
                }
                return Err(Reason::ImageOutside);
            }
            if kind != Kind::Folder {
                return Err(Reason::ImageMissing);
            }
            kind = self.disk.look(&at).map_err(|_| Reason::ImageMissing)?;
            if kind == Kind::Link {
                links += 1;
                let to = self.disk.read_link(&at).ok().filter(|_| links <= LINKS);
                let mut to = parts(&to.ok_or(Reason::ImageMissing)?);
                at.pop();
                kind = Kind::Folder;
                to.append(&mut rest);
                rest = to;
            }
        }
        if !at.starts_with(root) {
            return Err(Reason::ImageOutside);
        }
        match kind {
            Kind::File { len, stamp } => Ok((at, len, stamp)),
            _ => Err(Reason::ImageMissing),
        }
    }
}

enum Part {
    /// The path starts at a root of the disk.
    Root(PathBuf),
    Up,
    Name(OsString),
}

fn parts(path: &Path) -> VecDeque<Part> {
    let mut out = VecDeque::new();
    let mut root = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Prefix(_) | Component::RootDir => root.push(c),
            Component::CurDir => {}
            Component::ParentDir => out.push_back(Part::Up),
            Component::Normal(name) => out.push_back(Part::Name(name.to_owned())),
        }
    }
    if !root.as_os_str().is_empty() {
        out.push_front(Part::Root(root));
    }
    out
}

impl ImageFiles for ProjectImages {
    fn read(&self, address: &str, limit: u64) -> Result<ImageFile, Reason> {
        let (path, len, stamp) = self.find(address)?;
        if len > limit {
            return Err(Reason::ImageLarge);
        }
        let bytes = self.disk.read(&path, limit + 1).map_err(|_| Reason::ImageMissing)?;
        // It grew since.
        if bytes.len() as u64 > limit {
            return Err(Reason::ImageLarge);
        }
        Ok(ImageFile { bytes, stamp })
    }

    fn stamp(&self, address: &str) -> Option<u64> {
        self.find(address).ok().map(|(_, _, stamp)| stamp)
    }
}
