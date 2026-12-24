//! The page of `web/`, built as docs/phone.md says, and the browsers that open it. All of it is
//! made once for its sources and kept beside other things cargo builds.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::service::{alone, kept, ran};

/// What the page is built from.
const SOURCES: [&str; 7] = [
    "package.json",
    "package-lock.json",
    "tsconfig.json",
    "index.html",
    "src",
    "public",
    "scripts",
];

pub fn web() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().unwrap().join("web")
}

/// Every file of `names` under `web`, with its name there.
fn files(web: &Path, names: &[&str]) -> Vec<(PathBuf, Vec<u8>)> {
    let mut todo: Vec<PathBuf> = names.iter().map(PathBuf::from).collect();
    let mut out = Vec::new();
    while let Some(name) = todo.pop() {
        let at = web.join(&name);
        if at.is_dir() {
            todo.extend(
                std::fs::read_dir(&at)
                    .unwrap()
                    .map(|e| name.join(e.unwrap().file_name())),
            );
        } else {
            out.push((name, std::fs::read(&at).unwrap()));
        }
    }
    out.sort();
    out
}

fn sum(files: &[(PathBuf, Vec<u8>)]) -> String {
    let mut all = Sha256::new();
    for (name, bytes) in files {
        all.update(format!("{}\n{}\n", name.display(), bytes.len()));
        all.update(bytes);
    }
    all.finalize()[..6].iter().map(|b| format!("{b:02x}")).collect()
}

/// A folder made by `make` once, whole or not at all.
fn once(dir: PathBuf, make: impl FnOnce(&Path)) -> PathBuf {
    if !dir.exists() {
        let new = dir.with_extension("new");
        // Left by a run that was ended.
        let _ = std::fs::remove_dir_all(&new);
        std::fs::create_dir_all(&new).unwrap();
        make(&new);
        std::fs::rename(&new, &dir).unwrap();
    }
    dir
}

pub fn node() -> Command {
    Command::new("node")
}

/// A folder with the packages of the page's lock file.
pub fn packages() -> &'static Path {
    static THERE: OnceLock<PathBuf> = OnceLock::new();
    THERE.get_or_init(|| {
        let lock = files(&web(), &["package.json", "package-lock.json"]);
        alone("phone-packages", || {
            once(kept().join(format!("phone-packages-{}", sum(&lock))), |dir| {
                put(&lock, dir);
                ran(Command::new("npm")
                    .args(["ci", "--no-audit", "--no-fund"])
                    .current_dir(dir));
            })
        })
    })
}

fn put(files: &[(PathBuf, Vec<u8>)], to: &Path) {
    for (name, bytes) in files {
        let at = to.join(name);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
}

/// The sources with their packages, as after `npm ci`, outside of the repository.
pub fn sources() -> &'static Path {
    static THERE: OnceLock<PathBuf> = OnceLock::new();
    THERE.get_or_init(|| {
        let all = files(&web(), &[&SOURCES[..], &["tests"]].concat());
        let packages = packages();
        alone("phone-sources", || {
            once(kept().join(format!("phone-sources-{}", sum(&all))), |dir| {
                put(&all, dir);
                std::os::unix::fs::symlink(packages.join("node_modules"), dir.join("node_modules")).unwrap();
            })
        })
    })
}

/// The page, ready to be served.
pub fn site() -> &'static Path {
    static THERE: OnceLock<PathBuf> = OnceLock::new();
    THERE.get_or_init(|| {
        let sources = sources();
        alone("phone-site", || {
            once(sources.join("dist"), |dir| {
                let mut build = Command::new("npm");
                build.args(["run", "--silent", "build", "--", "--out"]).arg(dir);
                ran(build.current_dir(sources));
            })
        })
    })
}

/// How each browser starts on this computer. One that is not there fails the test.
pub fn browsers() -> &'static Value {
    static THERE: OnceLock<Value> = OnceLock::new();
    THERE.get_or_init(|| {
        let mut ready = node();
        ready.arg(sources().join("scripts/browsers.mjs"));
        ready.arg("--packages").arg(packages());
        ready.arg("--libraries").arg(kept().join("phone-libraries"));
        let out = alone("phone-browsers", || ran(&mut ready));
        serde_json::from_str(&out).unwrap()
    })
}
