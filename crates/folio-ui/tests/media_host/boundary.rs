//! Which part of folio may touch files, the network and other programs.

use std::path::{Path, PathBuf};

/// The code of `krate` without its tests and comments, file by file.
fn sources(krate: &str) -> Vec<(PathBuf, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut folders = vec![crates.join(krate).join("src")];
    let mut out = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let all = std::fs::read_to_string(&path).unwrap();
                let code = all.split("#[cfg(test)]\nmod tests").next().unwrap();
                let lines = code.lines().filter(|l| !l.trim_start().starts_with("//"));
                out.push((path, lines.collect::<Vec<_>>().join("\n")));
            }
        }
    }
    assert!(!out.is_empty());
    out
}

/// Ways to a file, a connection or another program.
const TOUCHES: [&str; 21] = [
    "std::fs",
    "fs::",
    "File::",
    "std::net",
    "TcpStream",
    "UdpSocket",
    "std::process",
    "Command::",
    ".exists()",
    ".is_file()",
    ".is_dir()",
    ".metadata()",
    ".symlink_metadata()",
    ".canonicalize()",
    ".read_dir()",
    ".read_link()",
    "ImageSource",
    ".network_images",
    "http_get",
    "WebView",
    "include!(",
];

fn touching(krate: &str, of: impl Fn(&Path) -> bool) -> Vec<String> {
    let files = sources(krate).into_iter().filter(|(path, _)| of(path));
    files
        .flat_map(|(path, code)| {
            let found = TOUCHES.iter().filter(move |t| code.contains(*t));
            found.map(|t| format!("{}: {t}", path.display())).collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn the_window_and_the_model_open_no_file_no_connection_and_no_program() {
    assert_eq!(touching("folio-ui", |_| true), [""; 0]);
    assert_eq!(touching("folio-core", |_| true), [""; 0]);
}

#[test]
fn only_the_file_host_reads_images() {
    let readers = |krate: &str| -> Vec<PathBuf> {
        let all = sources(krate).into_iter();
        let mine = all.filter(|(_, code)| code.contains("impl ImageFiles for"));
        mine.map(|(path, _)| path).collect()
    };
    assert!(readers("folio-ui").is_empty());
    let host = readers("folio");
    assert_eq!(host.len(), 1);
    assert!(host[0].ends_with("src/window/media.rs"));
    // It has the disk, and nothing that goes to the network or starts a program.
    let found = touching("folio", |p| p.ends_with("window/media.rs"));
    let disk = ["std::fs", " fs::", "File::", ".is_file()", ".is_dir()"];
    let other = found.iter().filter(|f| !disk.iter().any(|d| f.ends_with(d)));
    assert_eq!(other.collect::<Vec<_>>(), [""; 0]);
}

/// What draws the diagrams has nothing that could ask the network or start a browser.
#[test]
fn the_diagrams_come_with_no_browser_and_no_network() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).unwrap();
    let package = |name: &str| -> Vec<String> {
        let start = format!("name = \"{name}\"\n");
        let found = lock.split("[[package]]").find(|p| p.contains(&start));
        let needs = found.and_then(|p| p.split("dependencies = [").nth(1));
        let lines = needs.into_iter().flat_map(|p| p.split(']').next().unwrap().lines());
        lines
            .filter_map(|l| l.trim().trim_matches([',', '"']).split(' ').next())
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let mut all = vec!["mermaid-rs-renderer".to_owned()];
    let mut at = 0;
    while at < all.len() {
        for next in package(&all[at]) {
            if !all.contains(&next) {
                all.push(next);
            }
        }
        at += 1;
    }
    assert!(all.len() > 1, "{all:?}");
    let bad = [
        "reqwest",
        "ureq",
        "hyper",
        "curl",
        "tokio",
        "headless_chrome",
        "chromiumoxide",
        "wry",
        "v8",
        "boa_engine",
        "rquickjs",
        "deno_core",
    ];
    let found: Vec<_> = all.iter().filter(|n| bad.contains(&n.as_str())).collect();
    assert_eq!(found, [""; 0]);
}
