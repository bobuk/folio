//! The project is the wall: nothing outside it is even asked about.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use folio::window::media::{Disk, Kind, ProjectImages, RealDisk};
use folio_ui::{ImageFiles, Reason};
use rstest::rstest;
use tempfile::TempDir;

use super::*;

/// The real disk that writes down what is touched.
#[derive(Default)]
pub struct Seen {
    pub touched: Mutex<Vec<PathBuf>>,
    pub read: Mutex<Vec<PathBuf>>,
}

impl Disk for Seen {
    fn look(&self, path: &Path) -> io::Result<Kind> {
        self.touched.lock().unwrap().push(path.into());
        RealDisk.look(path)
    }

    fn read_link(&self, path: &Path) -> io::Result<PathBuf> {
        self.touched.lock().unwrap().push(path.into());
        RealDisk.read_link(path)
    }

    fn read(&self, path: &Path, limit: u64) -> io::Result<Vec<u8>> {
        self.touched.lock().unwrap().push(path.into());
        self.read.lock().unwrap().push(path.into());
        RealDisk.read(path, limit)
    }
}

const LIMIT: u64 = 1000;

/// What reading `address` gives, and what was touched for it.
fn ask(d: &TempDir, address: &str) -> (Result<Vec<u8>, Reason>, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let images = ProjectImages::over(&plan(d), seen.clone());
    let got = images.read(address, LIMIT).map(|f| f.bytes);
    assert_eq!(
        images.stamp(address).is_some(),
        matches!(got, Ok(_) | Err(Reason::ImageLarge))
    );
    (got, seen)
}

/// Nothing outside `root` was touched.
fn kept_inside(d: &TempDir, root: &str, seen: &Seen) {
    let root = d.path().join(root).canonicalize().unwrap();
    let out: Vec<_> = (seen.touched.lock().unwrap().iter())
        .filter(|p| !p.starts_with(&root))
        .cloned()
        .collect();
    assert!(out.is_empty(), "{out:?}");
}

/// Files around the document, each with its own path as its bytes.
fn filled(mark: Option<&str>) -> TempDir {
    let d = nested(mark);
    for path in [
        "outer/secret.png",
        "outer/project-two/a.png",
        "outer/project/root.png",
        "outer/project/docs/up.png",
        "outer/project/docs/deep/here.png",
        "outer/project/docs/deep/images/in a folder.png",
    ] {
        put(&d, path, path.as_bytes());
    }
    d
}

#[rstest]
#[case("here.png", "docs/deep/here.png")]
#[case("./images/in%20a%20folder.png", "docs/deep/images/in a folder.png")]
#[case("../up.png", "docs/up.png")]
#[case("../../root.png", "root.png")]
#[case("images/../../../docs/./up.png", "docs/up.png")]
#[case("../../../project/root.png", "root.png")]
fn a_path_starts_at_the_document_and_stays_in_its_project(
    #[case] address: &str,
    #[case] file: &str,
    #[values(".git", ".jj")] mark: &str,
) {
    let d = filled(Some(mark));
    let (got, seen) = ask(&d, address);
    assert_eq!(got.unwrap(), format!("outer/project/{file}").as_bytes());
    kept_inside(&d, "outer/project", &seen);
    assert!(seen.read.lock().unwrap()[0].ends_with(file));
}

#[test]
fn with_no_repository_the_project_is_the_folder_of_the_document() {
    let d = filled(None);
    let (got, seen) = ask(&d, "images/in%20a%20folder.png");
    assert!(got.is_ok());
    kept_inside(&d, "outer/project/docs/deep", &seen);
    let (got, seen) = ask(&d, "../up.png");
    assert_eq!(got, Err(Reason::ImageOutside));
    assert_eq!(seen.touched.lock().unwrap().len(), 0);
}

#[rstest]
#[case("../../../secret.png")]
#[case("../../../nothing-there.png")]
#[case("../../../project-two/a.png")]
#[case("..%2F..%2F..%2Fsecret.png")]
#[case("images/../../../../../secret.png")]
#[case("/etc/hosts")]
#[case("/nothing-there.png")]
fn a_path_out_of_the_project_is_refused_before_anything_is_asked_there(#[case] address: &str) {
    let d = filled(Some(".git"));
    let (got, seen) = ask(&d, address);
    assert_eq!(got, Err(Reason::ImageOutside));
    kept_inside(&d, "outer/project", &seen);
    assert_eq!(seen.read.lock().unwrap().len(), 0);
}

#[test]
fn a_whole_path_into_the_project_is_one_of_its_files() {
    let d = filled(Some(".git"));
    let whole = d.path().canonicalize().unwrap().join("outer/project/root.png");
    let (got, seen) = ask(&d, whole.to_str().unwrap());
    assert!(got.is_ok());
    kept_inside(&d, "outer/project", &seen);
}

#[rstest]
#[case("https://example.com/a.png", Reason::ImageNetwork)]
#[case("HTTPS://example.com/a.png", Reason::ImageNetwork)]
#[case("//example.com/here.png", Reason::ImageNetwork)]
#[case("\\\\server\\share\\here.png", Reason::ImageNetwork)]
#[case("smb://server/here.png", Reason::ImageNetwork)]
#[case("file:here.png", Reason::ImageScheme)]
#[case("data:image/png;base64,AAAA", Reason::ImageScheme)]
#[case("ssh+git://x/here.png", Reason::ImageScheme)]
fn an_address_that_is_no_path_touches_nothing(#[case] address: &str, #[case] why: Reason) {
    let d = filled(Some(".git"));
    let (got, seen) = ask(&d, address);
    assert_eq!(got, Err(why));
    assert_eq!(seen.touched.lock().unwrap().len(), 0);
}

#[test]
fn a_large_file_is_not_opened_and_a_folder_is_no_image() {
    let d = filled(Some(".git"));
    put(&d, "outer/project/large.png", &[7; LIMIT as usize + 1]);
    put(&d, "outer/project/full.png", &[7; LIMIT as usize]);
    let (got, seen) = ask(&d, "../../large.png");
    assert_eq!(got, Err(Reason::ImageLarge));
    assert_eq!(seen.read.lock().unwrap().len(), 0);
    assert_eq!(ask(&d, "../../full.png").0.unwrap().len(), LIMIT as usize);
    for address in ["images", "nothing.png", "here.png/a.png"] {
        assert_eq!(ask(&d, address).0, Err(Reason::ImageMissing), "{address}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_is_followed_inside_the_project_and_refused_out_of_it() {
    let d = filled(Some(".git"));
    let outer = d.path().canonicalize().unwrap().join("outer");
    let at = |name: &str| format!("outer/project/docs/deep/{name}");
    link(&d, &at("in.png"), "../up.png");
    link(&d, &at("whole.png"), outer.join("project/root.png"));
    link(&d, &at("folder"), "../../docs");
    link(&d, &at("again.png"), "in.png");
    for (address, file) in [
        ("in.png", "docs/up.png"),
        ("whole.png", "root.png"),
        ("folder/up.png", "docs/up.png"),
        ("again.png", "docs/up.png"),
        // `..` goes up from where the link leads, as for any program.
        ("folder/../root.png", "root.png"),
    ] {
        let (got, seen) = ask(&d, address);
        assert_eq!(got.unwrap(), format!("outer/project/{file}").as_bytes(), "{address}");
        kept_inside(&d, "outer/project", &seen);
    }
    link(&d, &at("out.png"), "../../../secret.png");
    link(&d, &at("root-out.png"), outer.join("secret.png"));
    link(&d, &at("away"), "../../..");
    link(&d, &at("two.png"), "out.png");
    link(&d, &at("gone.png"), outer.join("nothing-there.png"));
    for address in ["out.png", "root-out.png", "away/secret.png", "two.png", "gone.png"] {
        let (got, seen) = ask(&d, address);
        assert_eq!(got, Err(Reason::ImageOutside), "{address}");
        kept_inside(&d, "outer/project", &seen);
        assert_eq!(seen.read.lock().unwrap().len(), 0, "{address}");
    }
    link(&d, &at("round.png"), "round.png");
    link(&d, &at("dead.png"), "nothing.png");
    for address in ["round.png", "dead.png"] {
        assert_eq!(ask(&d, address).0, Err(Reason::ImageMissing), "{address}");
    }
}

#[cfg(unix)]
#[test]
fn a_pipe_is_never_opened() {
    let d = filled(Some(".git"));
    let pipe = d.path().join("outer/project/docs/deep/pipe.png");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    let (got, seen) = ask(&d, "pipe.png");
    assert_eq!(got, Err(Reason::ImageMissing));
    assert_eq!(seen.read.lock().unwrap().len(), 0);
}
