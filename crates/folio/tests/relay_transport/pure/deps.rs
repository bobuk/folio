//! The crates a package is built with, in every feature and for every target.

use std::path::Path;

use crate::service::{cargo, ran};

/// Each crate folio-core may be built with. A new one is read first: it opens no file and no
/// socket, starts nothing and reads no environment, with the features it has here. (`libc` is what
/// `cpufeatures` asks for the abilities of an ARM processor.)
const REVIEWED: &[&str] = &[
    "annotate-snippets",
    "anstyle",
    "arraydeque",
    "autocfg",
    "bitflags",
    "block-buffer",
    "cfg-if",
    "const-oid",
    "core_detect",
    "cpufeatures",
    "crypto-common",
    "digest",
    "encoding_rs",
    "encoding_rs_io",
    "equivalent",
    "foldhash",
    "granit-parser",
    "hashbrown",
    "hybrid-array",
    "indexmap",
    "itoa",
    "libc",
    "memchr",
    "multiversion_no_op",
    "num-traits",
    "proc-macro2",
    "pulldown-cmark",
    "quote",
    "rustversion",
    "scopeguard",
    "serde",
    "serde-saphyr",
    "serde_core",
    "serde_derive",
    "serde_json",
    "sha2",
    "simdutf8",
    "smallvec",
    "syn",
    "thiserror",
    "thiserror-impl",
    "typenum",
    "unicase",
    "unicode-ident",
    "unicode-width",
    "zmij",
];

/// The same for the features of the crates it names itself: `serde-saphyr` reads files with one.
const FEATURES: &[(&str, &[&str])] = &[
    ("pulldown-cmark", &[]),
    ("serde", &["default", "derive", "serde_derive", "std"]),
    ("serde-saphyr", &["deserialize"]),
    ("serde_json", &["alloc", "default", "indexmap", "preserve_order", "std"]),
    ("sha2", &["alloc", "default", "oid"]),
    ("thiserror", &["default", "std"]),
];

/// What is not reviewed among the crates of `package`, and how many there are at all.
fn wrong(manifest: &Path, package: &str) -> (Vec<String>, usize) {
    let mut cmd = cargo();
    // Its own answer for this package alone: other members of the workspace ask for more features.
    cmd.args([
        "tree",
        "--package",
        package,
        "--edges",
        "normal,build",
        "--target",
        "all",
        "--all-features",
    ]);
    cmd.args([
        "--prefix",
        "none",
        "--no-dedupe",
        "--format",
        "{p}|{f}",
        "--manifest-path",
    ])
    .arg(manifest);
    if package == "folio-core" {
        cmd.arg("--locked");
    } else {
        cmd.arg("--offline");
    }
    let out = ran(&mut cmd);
    let mut all: Vec<&str> = out.lines().filter(|l| !l.is_empty()).collect();
    all.sort();
    all.dedup();
    let mut wrong = Vec::new();
    for line in &all {
        let (crate_, features) = line.split_once('|').unwrap();
        let name = crate_.split(' ').next().unwrap();
        if name == package {
            continue;
        }
        if !REVIEWED.contains(&name) {
            wrong.push(name.to_string());
        }
        if let Some((_, fine)) = FEATURES.iter().find(|(n, _)| *n == name) {
            let new = features.split(',').filter(|f| !f.is_empty() && !fine.contains(f));
            wrong.extend(new.map(|f| format!("{name}/{f}")));
        }
    }
    (wrong, all.len())
}

pub fn of_folio_core() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let (wrong, all) = wrong(&root, "folio-core");
    assert_eq!(wrong, [""; 0], "read these crates, then add them to REVIEWED");
    assert!(all > 20, "{all} crates seen");
}

/// A made-up workspace: `core` with this in its manifest, a crate `wires` with an optional crate
/// `sockets`, and `sha2` with a feature nobody reviewed.
fn made_up(core: &str, shared: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let put = |name: &str, more: &str| {
        let at = dir.path().join(name);
        std::fs::create_dir_all(at.join("src")).unwrap();
        std::fs::write(at.join("src/lib.rs"), "").unwrap();
        let head = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
        std::fs::write(at.join("Cargo.toml"), format!("{head}{more}")).unwrap();
    };
    put("sockets", "");
    put("sha2", "[features]\nfiles = []\n");
    put(
        "wires",
        "[dependencies]\nsockets = { path = \"../sockets\", optional = true }\n",
    );
    // A crate that passes, with a way to one that does not.
    put(
        "memchr",
        "[dependencies]\nsockets = { path = \"../sockets\", optional = true }\n[features]\nnet = [\"dep:sockets\"]\n",
    );
    put("core", core);
    let root = dir.path().join("Cargo.toml");
    let members = "members = [\"core\", \"memchr\", \"sha2\", \"sockets\", \"wires\"]";
    let text = format!("[workspace]\nresolver = \"3\"\n{members}\n[workspace.dependencies]\n{shared}\n");
    std::fs::write(&root, text).unwrap();
    wrong(&root, "core").0
}

pub fn finds_every_way_in() {
    let plain = "sockets = { path = \"../sockets\" }";
    let found = |core: &str, shared: &str, wanted: &[&str]| {
        assert_eq!(made_up(core, shared), wanted, "{core}\n{shared}");
    };
    found(&format!("[dependencies]\n{plain}"), "", &["sockets"]);
    found(
        "[dependencies]\nsockets = { path = \"../sockets\", optional = true }",
        "",
        &["sockets"],
    );
    found(
        &format!("[target.'cfg(windows)'.dependencies]\n{plain}"),
        "",
        &["sockets"],
    );
    found(
        &format!("[target.aarch64-apple-darwin.dependencies]\n{plain}"),
        "",
        &["sockets"],
    );
    found(&format!("[build-dependencies]\n{plain}"), "", &["sockets"]);
    found(
        "[dependencies]\nserde = { package = \"sockets\", path = \"../sockets\" }",
        "",
        &["sockets"],
    );
    let inherited = "[dependencies]\nsockets.workspace = true";
    found(inherited, "sockets = { path = \"sockets\" }", &["sockets"]);
    // Behind a feature of a crate that passes: turned on here, by inheritance, by a feature of ours.
    let deep = "[dependencies]\nmemchr = { path = \"../memchr\", features = [\"net\"] }";
    found(deep, "", &["sockets"]);
    let inherited = "[dependencies]\nmemchr.workspace = true";
    found(
        inherited,
        "memchr = { path = \"memchr\", features = [\"net\"] }",
        &["sockets"],
    );
    let ours = "[dependencies]\nmemchr = { path = \"../memchr\" }\n[features]\nmore = [\"memchr/net\"]";
    found(ours, "", &["sockets"]);
    found(
        "[dependencies]\nsha2 = { path = \"../sha2\", features = [\"files\"] }",
        "",
        &["sha2/files"],
    );
    // And no more than that.
    found("[dependencies]\nmemchr = { path = \"../memchr\" }", "", &[]);
    found(&format!("[dev-dependencies]\n{plain}"), "", &[]);
}
