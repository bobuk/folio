//! Ordinary Markdown opens as it is (SPEC §3.1): reading it, in the window or by a command, changes
//! no byte of it and nothing in its folder, and its text is never written. folio's own files read,
//! fail and are written as before.

mod common;

use common::{Sandbox, folio, sandbox, tree};
use rstest::rstest;
use serde_json::Value;

const FENCED: &str = "# Code\n\n```md\n## not a heading\n- [ ] a\n- [ ] b\n```\n";

/// The files a person may have, and the ids of the blocks each one makes.
fn inputs() -> Vec<(&'static str, String, &'static [&'static str])> {
    let own = |s: &str| s.to_string();
    vec![
        ("empty", own(""), &[]),
        ("spaces", own("\n\n  \n"), &[]),
        ("no heading", own("One.\n\nTwo.\n"), &["top"]),
        (
            "text before the first heading",
            own("One.\n\n# A\n\ntwo\n"),
            &["top", "a"],
        ),
        (
            "repeated headings",
            own("# A\n\n1\n\n# A\n\n2\n\n# A\n\n3\n"),
            &["a", "a-2", "a-3"],
        ),
        (
            "yaml",
            own("---\ntitle: My plan\ntags: [x]\n---\n\n# A\n\ntext\n"),
            &["a"],
        ),
        (
            "unicode",
            own("# Ціль\n\nтекст — «слова» 🍎\n\n# 日本\n\n本文\n"),
            &["ціль", "日本"],
        ),
        ("a mark of byte order", own("\u{feff}# A\n\ntext\n"), &["a"]),
        ("crlf", own("# A\r\n\r\ntext\r\n\r\n# B\r\n\r\nmore\r\n"), &["a", "b"]),
        ("no newline at the end", own("# A\n\ntext"), &["a"]),
        ("code", own(FENCED), &["code"]),
        (
            "folio's own signs",
            own("# A {#x .decision}\n\nq> asks\n\na> {#t0001.2} answers\n\n{#id}\n"),
            &["a-x-decision"],
        ),
    ]
}

fn write(d: &Sandbox, name: &str, text: &str) {
    std::fs::write(d.path().join(name), text).unwrap();
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// Every command that only reads.
const READS: [&[&str]; 6] = [
    &["show", "doc.md"],
    &["show", "doc.md", "--json"],
    &["pending", "doc.md"],
    &["wait", "doc.md", "--timeout", "0"],
    &["result", "doc.md", "--json"],
    &["fmt", "doc.md", "--dry-run"],
];

#[test]
fn reading_ordinary_markdown_changes_nothing_in_its_folder() {
    for (what, text, ids) in inputs() {
        let d = sandbox();
        write(&d, "doc.md", &text);
        let before = tree(&d.path());
        for args in READS {
            let r = folio(&d.path(), args, None);
            // Nothing in a file with no words can be a result.
            assert_eq!(r.code, 0, "{what}, {args:?}: {}", r.err);
        }
        let shown = json(&folio(&d.path(), READS[1], None).out);
        let blocks = shown["document"]["blocks"].as_array().unwrap();
        let got: Vec<&str> = blocks.iter().map(|b| b["id"].as_str().unwrap()).collect();
        assert_eq!(got, ids, "{what}");
        assert_eq!(shown["document"]["threads"], serde_json::json!([]), "{what}");
        assert_eq!(tree(&d.path()), before, "{what}");
    }
}

#[cfg(unix)]
#[test]
fn a_folder_that_takes_no_files_is_enough_to_read() {
    use std::os::unix::fs::PermissionsExt;

    let d = sandbox();
    write(&d, "doc.md", FENCED);
    let before = tree(&d.path());
    let mode = |m| std::fs::set_permissions(d.path(), PermissionsExt::from_mode(m)).unwrap();
    mode(0o555);
    let codes = READS.map(|args| folio(&d.path(), args, None).code);
    #[cfg(feature = "window")]
    {
        let mut w = common::window::Win::of_file(&d.doc("doc.md"), (900.0, 900.0));
        w.rest();
        assert!(w.has("block-code"));
    }
    mode(0o755);
    assert_eq!(codes, [0; 6]);
    assert_eq!(tree(&d.path()), before);
}

#[cfg(feature = "window")]
#[test]
fn a_window_that_opens_and_closes_changes_nothing_in_the_folder() {
    use rune::Key;

    for (what, text, ids) in inputs() {
        let d = sandbox();
        write(&d, "doc.md", &text);
        let before = tree(&d.path());
        let mut w = common::window::Win::of_file(&d.doc("doc.md"), (900.0, 900.0));
        for id in ids {
            assert!(w.has(&format!("block-{id}")), "{what}: {id}");
        }
        assert!(!w.has("page-error") && !w.has("conflict"), "{what}");
        w.key(Key::Command('w'), true);
        drop(w);
        assert_eq!(tree(&d.path()), before, "{what}");
    }
}

#[cfg(feature = "window")]
#[test]
fn the_window_of_ordinary_markdown_has_no_way_to_write_its_text() {
    use folio::window::FileHost;
    use folio_ui::Host;

    let d = sandbox();
    write(&d, "doc.md", "# A\n\ntext\n");
    let mut w = common::window::Win::of_file(&d.doc("doc.md"), (900.0, 900.0));
    let (x, y) = w.rt.find("md-a").unwrap();
    for _ in 0..2 {
        w.rt.pointer_down(x, y);
        w.rt.pointer_up(x, y);
    }
    w.rest();
    assert!(!w.has("edit-field"));
    let host = FileHost::new(&d.doc("doc.md"));
    assert!(!host.text_edits() && !host.history());
    let edit = folio_core::Op::person(folio_core::Kind::Edit {
        block: "a".into(),
        base: None,
        text: "mine".into(),
    });
    assert!(host.apply(edit).is_err());
    assert_eq!(tree(&d.path()).len(), 1);
}

#[test]
fn no_command_writes_the_text_of_ordinary_markdown() {
    let d = sandbox();
    write(&d, "doc.md", "# A\n\ntext\n");
    let shown = json(&folio(&d.path(), &["show", "doc.md", "--json"], None).out);
    let base = shown["versions"]["a"].as_str().unwrap().to_string();
    let before = tree(&d.path());
    for args in [
        &["revise", "doc.md", "a", "--base", &base, "mine"][..],
        &["add", "doc.md", "b", "mine"],
        &["remove", "doc.md", "a", "--base", &base],
    ] {
        let r = folio(&d.path(), args, None);
        assert_eq!(r.code, 4, "{args:?}: {}{}", r.out, r.err);
        assert!(r.err.contains("ordinary Markdown"), "{args:?}: {}", r.err);
    }
    assert_eq!(tree(&d.path()), before);
}

#[test]
fn check_and_fmt_mean_what_they_did() {
    let d = sandbox();
    write(&d, "doc.md", "# A\n\ntext\n");
    let r = folio(&d.path(), &["check", "doc.md"], None);
    assert_eq!(r.code, 6, "it is still not a folio file: {}", r.err);
    assert_eq!(folio(&d.path(), &["fmt", "doc.md"], None).code, 0);
    let text = std::fs::read_to_string(d.path().join("doc.md")).unwrap();
    assert!(text.starts_with("---\nfolio: 1\n"), "{text}");
    assert_eq!(folio(&d.path(), &["check", "doc.md"], None).code, 0);
}

#[rstest]
#[case::of_a_newer_folio("---\nfolio: 2\n---\n\n## A {#a}\n", 6)]
#[case::with_no_version("---\nfolio:\n---\n\n## A {#a}\n", 6)]
#[case::two_blocks_with_one_id("---\nfolio: 1\n---\n\n## A {#a}\n\n1\n\n## B {#a}\n\n2\n", 7)]
fn a_folio_file_that_does_not_read_is_not_taken_for_ordinary_markdown(#[case] text: &str, #[case] code: i32) {
    let d = sandbox();
    write(&d, "doc.md", text);
    let r = folio(&d.path(), &["ask", "doc.md", "a", "why?"], None);
    assert_eq!(r.code, code, "{}", r.err);
    assert_eq!(folio(&d.path(), &["check", "doc.md"], None).code, code);
    assert_eq!(std::fs::read_to_string(d.path().join("doc.md")).unwrap(), text);
    assert!(!d.path().join(".folio").exists());
}

#[test]
fn a_folio_file_keeps_its_discussion_in_itself() {
    let d = sandbox();
    let text = "---\nfolio: 1\nstate: open\n---\n\n## A {#a}\n\ntext\n";
    write(&d, "doc.md", text);
    assert_eq!(folio(&d.path(), &["ask", "doc.md", "a", "why?"], None).code, 0);
    let now = std::fs::read_to_string(d.path().join("doc.md")).unwrap();
    assert_eq!(now, format!("{text}\nq> {{#t0001.1 kind=question}}\nq> why?\n"));
    let beside: Vec<String> = common::names(&d.path());
    assert_eq!(beside, ["doc.md"], "nothing of it is beside the file");
}

#[test]
fn a_file_that_is_no_text_is_an_error() {
    let d = sandbox();
    std::fs::write(d.path().join("doc.md"), b"# A\n\xff\xfe\n").unwrap();
    let r = folio(&d.path(), &["show", "doc.md"], None);
    assert_ne!(r.code, 0);
}
