//! The commands of docs/phone.md, word for word: only ports, hosts and folders are of the test.

use std::path::Path;
use std::process::Command;

use folio::host::share::helper::Link;
use folio_core::markdown::parse;

use crate::computer::{Computer, computer};
use crate::service::{Service, cargo, ran};
use crate::{file, root, section};

/// The commands in the blocks of code of a part of the guide.
fn commands(part: &str, kind: &str) -> Vec<Vec<String>> {
    let text = section(&file("docs/phone.md"), part);
    let begin = format!(
        "```{kind}
"
    );
    let blocks = text.split(&begin).skip(1).map(|b| b.split("```").next().unwrap());
    let lines = blocks.flat_map(str::lines).filter(|l| !l.trim().is_empty());
    lines
        .map(|l| l.split_whitespace().map(String::from).collect())
        .collect()
}

fn line(command: &[String]) -> String {
    command.join(" ")
}

/// Status and body of `url`, asked for as `host`.
fn fetched(url: &str, host: &str) -> (u16, String) {
    let script = "import http from 'node:http';
        http.get(process.argv[1], { headers: { host: process.argv[2] } }, async (r) => {
          let all = ''; for await (const c of r) all += c;
          console.log(JSON.stringify([r.statusCode, all]));
        });";
    let mut node = Command::new("node");
    let out = ran(node.args(["--input-type=module", "-e", script, url, host]));
    serde_json::from_str(&out).unwrap()
}

/// Copies the sources of the page, and nothing that was built or installed there.
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let name = e.file_name();
        if ["node_modules", "dist"].iter().any(|n| name == *n) {
            continue;
        }
        match e.file_type().unwrap().is_dir() {
            true => copy(&e.path(), &to.join(name)),
            false => drop(std::fs::copy(e.path(), to.join(name)).unwrap()),
        }
    }
}

fn is_the_page(service: &Service, host: &str) {
    let url = format!("http://127.0.0.1:{}", service.port);
    let (status, index) = fetched(&format!("{url}/"), host);
    assert_eq!(status, 200);
    assert!(
        index.contains("Content-Security-Policy") && index.contains("/app.js"),
        "{index}"
    );
    for asset in ["app.js", "style.css", "sw.js", "manifest.webmanifest", "about.json"] {
        let (status, text) = fetched(&format!("{url}/{asset}"), host);
        assert!(status == 200 && !text.contains("<html"), "{asset}");
    }
    let other = fetched(&format!("{url}/"), "another.example");
    assert!(!other.1.contains("/app.js"), "only its own host name has the page");
}

/// The page in the place where the guide has it, in a folder that is the root of the repository
/// for these commands.
fn built(c: &Computer) {
    let web = c.at.path().join("web");
    copy(&root().join("web"), &web);
    let steps = commands("## Building it", "sh");
    let said: Vec<String> = steps.iter().map(|s| line(s)).collect();
    assert_eq!(said, ["cd web", "npm ci", "npm run build"]);
    for step in &steps[1..] {
        let mut cmd = Command::new(&step[0]);
        ran(cmd.args(&step[1..]).current_dir(&web));
    }
    // Another folder, and never one with something else in it.
    let out = c.at.path().join("site");
    let build = |out: &Path| {
        let mut cmd = Command::new("npm");
        cmd.args(["run", "build", "--", "--out"])
            .arg(out)
            .current_dir(&web)
            .output()
            .unwrap()
    };
    assert!(build(&out).status.success());
    std::fs::write(out.join("mine.txt"), "mine").unwrap();
    assert!(!build(&out).status.success());
    assert_eq!(std::fs::read_to_string(out.join("mine.txt")).unwrap(), "mine");
    let names = |dir: &Path| crate::common::names(dir);
    assert_eq!(names(&web.join("dist")).len() + 1, names(&out).len());
}

pub fn build_and_serve() {
    let c = computer();
    built(&c);
    let all = commands("## Trying it on one computer", "sh");
    let start = &all[0];
    assert_eq!(
        line(start),
        "blindrelay --listen 127.0.0.1:7373 --app 127.0.0.1=web/dist"
    );
    let args: Vec<String> = start[1..].iter().map(|a| a.replace(":7373", ":0")).collect();
    let service = Service::start(&c.at.path(), &args.iter().map(String::as_str).collect::<Vec<_>>());
    is_the_page(&service, "127.0.0.1");

    let example = line(&all[1]);
    assert_eq!(example, "cargo run -p folio --example folio_phone -- try-phone");
    prepare(&c.at.path().join("try-phone"));
    let before = crate::common::names(&c.at.home_dir());
    assert_eq!(before, [""; 0], "the example shares nothing and keeps nothing");
    for share in &all[2..] {
        assert_eq!(share[..2], ["folio", "share"]);
        let args: Vec<String> = share[2..]
            .iter()
            .map(|a| a.replace(":7373", &format!(":{}", service.port)))
            .collect();
        let out = c.ok(&args.iter().map(String::as_str).collect::<Vec<_>>());
        if args[0] == "invite" {
            assert!(out.lines().any(|l| l.starts_with("folio1:")), "a code to paste");
        }
    }
    assert_eq!(all.len(), 5);
    c.linked(Link::Connected);
}

/// Runs the example as cargo built it.
fn prepare(dir: &Path) -> String {
    // Where cargo has it already, when these tests were built with all the others.
    let mut build = cargo();
    build.args(["build", "--locked", "-p", "folio", "--example", "folio_phone"]);
    let out = ran(build.args(["--message-format", "json"]));
    let messages = out
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok());
    let program = messages
        .filter_map(|m| m["executable"].as_str().map(String::from))
        .next_back();
    let mut cmd = Command::new(program.expect("cargo names the example"));
    ran(cmd.arg(dir).env("HOME", dir.parent().unwrap().join("nobody")))
}

pub fn the_service_file() {
    let unit = section(&file("docs/phone.md"), "## Serving it");
    let start = unit
        .lines()
        .find_map(|l| l.strip_prefix("ExecStart="))
        .expect("a service file");
    let args: Vec<&str> = start.split_whitespace().collect();
    assert!(args[0].ends_with("/blindrelay"));
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "index.html",
        "app.js",
        "style.css",
        "sw.js",
        "manifest.webmanifest",
        "about.json",
    ] {
        let text = if name == "index.html" {
            "Content-Security-Policy /app.js"
        } else {
            name
        };
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let ours = |a: &str| {
        a.replace(":7373", ":0")
            .replace("/srv/folio-page", dir.path().to_str().unwrap())
    };
    let ours: Vec<String> = args[1..].iter().map(|a| ours(a)).collect();
    let service = Service::start(dir.path(), &ours.iter().map(String::as_str).collect::<Vec<_>>());
    is_the_page(&service, "folio.example.org");
    assert!(
        unit.contains("reverse_proxy 127.0.0.1:7373"),
        "the proxy goes to the port of the service"
    );
    assert!(unit.contains("folio share address wss://folio.example.org"));
}

/// The document of the example has what the guide shows with it.
pub fn the_example() {
    let c = computer();
    let dir = c.at.path().join("try");
    let said = prepare(&dir);
    let file = dir.join("picnic.md");
    assert!(said.contains(file.to_str().unwrap()), "{said}");
    for word in ["folio open", "folio share on", "folio share invite", "docs/phone.md"] {
        assert!(said.contains(word), "{said}");
    }
    assert_eq!(crate::common::names(&dir), ["picnic.md"]);
    assert_eq!(
        crate::common::names(&c.at.path()),
        ["try", "try/picnic.md"],
        "nothing beside it"
    );
    let p = parse(&std::fs::read_to_string(&file).unwrap());
    assert!(p.folio && p.diagnostics.is_empty());
    assert_eq!(p.doc.meta.title.as_deref(), Some("A picnic for the reading club"));
    let waits = p
        .doc
        .blocks
        .iter()
        .filter(|b| b.content.decision().is_some_and(|d| d.holds()));
    assert_eq!((p.doc.blocks.len(), waits.count(), p.doc.threads.len()), (9, 4, 3));
    let checked = c.run(&["check", "try/picnic.md"]);
    assert_eq!(checked.code, 0, "{}", checked.err);
}
