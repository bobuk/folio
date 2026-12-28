//! Images of a document through the file host (SPEC §7): which files it reads, which it never
//! touches, and what the window shows of each. Every test has a project of its own.
#![cfg(feature = "window")]

mod common;
#[path = "media_files/project.rs"]
mod project;
#[path = "media_files/shown.rs"]
mod shown;

use std::path::Path;

use common::{Sandbox, sandbox};
use folio::host::DocFile;

pub fn png(w: u32, h: u32, [r, g, b]: [u8; 3]) -> Vec<u8> {
    rune::encode_png_rgba8(w, h, &[r, g, b, 255].repeat((w * h) as usize)).unwrap()
}

/// `outer/project/docs/deep/plan.md`; `mark` makes `project` one (`.git`), or nothing does.
pub fn nested(mark: Option<&str>) -> Sandbox {
    let d = sandbox();
    let docs = d.path().join("outer/project/docs/deep");
    std::fs::create_dir_all(&docs).unwrap();
    let project = d.path().join("outer/project");
    match mark {
        Some(".git") => common::git(&project),
        Some(mark) => std::fs::create_dir(project.join(mark)).unwrap(),
        None => {}
    }
    put(&d, "outer/project/docs/deep/plan.md", b"Words.\n");
    d
}

pub fn put(d: &Sandbox, path: &str, bytes: &[u8]) {
    let path = d.path().join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

pub fn plan(d: &Sandbox) -> DocFile {
    d.doc("outer/project/docs/deep/plan.md")
}

#[cfg(unix)]
pub fn link(d: &Sandbox, at: &str, to: impl AsRef<Path>) {
    std::os::unix::fs::symlink(to, d.path().join(at)).unwrap();
}
