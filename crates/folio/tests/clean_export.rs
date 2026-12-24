//! `folio export` and «Сохранить чистую копию» (SPEC §9.1): one text from both, in a new file only.
//! Whatever happens, the document and what is kept about it stay as they are.

mod common;

use std::path::Path;

use common::{Run, Sandbox, folio, sandbox, tree};
use folio::host::{self, DocFile, annotations};
use folio_core::{CharRange, Kind, MessageKind, Op, ThreadId};
use rstest::rstest;

const FOLIO: &str = include_str!("../../folio-core/tests/clean/folio.md");
const PLAIN: &str = include_str!("../../folio-core/tests/clean/plain.md");

/// What a copy must be: format, --include-options, --include-discussion.
fn expected(format: &str, options: bool, discussion: bool) -> &'static str {
    match (format, options, discussion) {
        ("folio", false, false) => include_str!("../../folio-core/tests/clean/folio.clean.md"),
        ("folio", true, false) => include_str!("../../folio-core/tests/clean/folio.options.md"),
        ("folio", false, true) => include_str!("../../folio-core/tests/clean/folio.discussion.md"),
        ("folio", true, true) => include_str!("../../folio-core/tests/clean/folio.both.md"),
        (_, false, false) => include_str!("../../folio-core/tests/clean/plain.clean.md"),
        (_, true, false) => include_str!("../../folio-core/tests/clean/plain.options.md"),
        (_, false, true) => include_str!("../../folio-core/tests/clean/plain.discussion.md"),
        (_, true, true) => include_str!("../../folio-core/tests/clean/plain.both.md"),
    }
}

fn thread(n: u32) -> ThreadId {
    ThreadId::from_number(n).unwrap()
}

/// Says about ordinary Markdown what the expected copies have.
fn discuss(file: &DocFile) {
    let ask = |block: &str, range: Option<(usize, usize)>, text: &str| {
        Op::person(Kind::Ask {
            thread: None,
            block: block.into(),
            range: range.map(|(start, end)| CharRange { start, end }),
            text: text.into(),
            kind: MessageKind::Question,
        })
    };
    let answer = Op::agent(Kind::Answer {
        thread: thread(2),
        to: None,
        text: "- they are not ripe\n- they are far".into(),
    });
    let ops = [
        ask("goal-kept-kept", Some((4, 9)), "How cheap?"),
        ask("fruit", None, "What about plums?"),
        answer,
        Op::person(Kind::CloseThread { thread: thread(1) }),
    ];
    for op in ops {
        host::apply(file, op, 1).unwrap();
    }
    // Nothing is marked in the last two: they wait for a choice.
    for block in ["fruit", "shop", "when"] {
        let lists = annotations::checklists(file).unwrap();
        let list = lists.iter().find(|l| l.block == block).unwrap();
        annotations::agree(file, list, None).unwrap();
    }
    let own = Kind::Own {
        block: "shop".into(),
        text: "The market.".into(),
        base: None,
    };
    host::apply(file, Op::person(own), 1).unwrap();
}

/// A document of `format` in a folder of its own.
fn setup(format: &str) -> Sandbox {
    let d = sandbox();
    let file = d.path().join("doc.md");
    if format == "folio" {
        std::fs::write(file, FOLIO).unwrap();
        return d;
    }
    // The person agreed while nothing was marked; then another program edited the text.
    let marked = "- [x] today\n- [x] tomorrow";
    let before = PLAIN
        .replace("Buy things.", "Buy cheap things.")
        .replace(marked, "- [ ] today\n- [ ] tomorrow");
    std::fs::write(&file, before).unwrap();
    discuss(&d.doc("doc.md"));
    std::fs::write(&file, PLAIN).unwrap();
    d
}

fn export(d: &Sandbox, to: &str, options: bool, discussion: bool) -> Run {
    let mut args = vec!["export", "doc.md", "--output", to];
    args.extend(options.then_some("--include-options"));
    args.extend(discussion.then_some("--include-discussion"));
    folio(&d.path(), &args, None)
}

#[rstest]
fn a_command_writes_the_copy_that_was_asked_for(
    #[values("folio", "plain")] format: &str,
    #[values(false, true)] options: bool,
    #[values(false, true)] discussion: bool,
) {
    let d = setup(format);
    let mut before = tree(&d.path());
    let r = export(&d, "copy.md", options, discussion);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(r.out, "copy.md\n");
    let want = expected(format, options, discussion);
    let got = std::fs::read_to_string(d.path().join("copy.md")).unwrap();
    assert_eq!(got, want, "\n{got}");
    before.push(("copy.md".into(), Some(want.into())));
    before.sort();
    assert_eq!(tree(&d.path()), before, "only the copy is new");
}

/// The ways to a file that is there already.
#[cfg(unix)]
#[rstest]
#[case::another_file("there.md")]
#[case::the_document("doc.md")]
#[case::the_document_by_another_way("sub/../doc.md")]
#[case::a_link_to_the_document("link.md")]
#[case::a_hard_link_to_the_document("hard.md")]
#[case::a_link_to_nothing("nowhere.md")]
#[case::a_folder("sub")]
#[case::the_annotations(".folio/doc.md.annotations.json")]
fn a_copy_never_goes_over_what_is_there(#[case] to: &str, #[values("folio", "plain")] format: &str) {
    use std::os::unix::fs::symlink;

    let d = setup(format);
    let at = |name: &str| d.path().join(name);
    std::fs::write(at("there.md"), "mine").unwrap();
    std::fs::create_dir(at("sub")).unwrap();
    symlink("doc.md", at("link.md")).unwrap();
    std::fs::hard_link(at("doc.md"), at("hard.md")).unwrap();
    symlink("gone.md", at("nowhere.md")).unwrap();
    if !at(to).exists() && to.starts_with(".folio") {
        std::fs::create_dir(at(".folio")).unwrap();
        std::fs::write(at(to), "{}").unwrap();
    }
    let read = |name: &str| std::fs::read(at(name)).ok();
    let all = ["there.md", "doc.md", ".folio/doc.md.annotations.json"];
    let before = all.map(read);
    let r = export(&d, to, false, false);
    assert_eq!(r.code, 4, "{}", r.err);
    assert_eq!(r.out, "");
    assert_eq!(all.map(read), before);
    assert!(at("nowhere.md").symlink_metadata().unwrap().is_symlink());
    assert!(!at("gone.md").exists());
}

#[rstest]
fn a_copy_that_cannot_be_written_leaves_nothing(#[values("folio", "plain")] format: &str) {
    let d = setup(format);
    let before = tree(&d.path());
    let r = export(&d, "no/such/folder/copy.md", true, true);
    assert_eq!(r.code, 4, "{}", r.err);
    assert_eq!(tree(&d.path()), before);
}

#[cfg(unix)]
#[rstest]
fn a_folder_that_takes_no_files_is_an_error(#[values("folio", "plain")] format: &str) {
    use std::os::unix::fs::PermissionsExt;

    let d = setup(format);
    let shut = d.path().join("shut");
    std::fs::create_dir(&shut).unwrap();
    let mode = |m| std::fs::set_permissions(&shut, PermissionsExt::from_mode(m)).unwrap();
    mode(0o555);
    // Root writes anywhere.
    let open = std::fs::write(shut.join("probe"), "").is_ok();
    let r = export(&d, "shut/copy.md", false, false);
    mode(0o755);
    if !open {
        assert_eq!(r.code, 1, "{}", r.err);
        assert!(r.err.contains("the copy is not saved"), "{}", r.err);
        assert_eq!(std::fs::read_dir(&shut).unwrap().count(), 0, "no half of it is left");
    }
}

#[test]
fn a_folio_file_with_errors_has_no_copy() {
    let d = sandbox();
    let twice = "---\nfolio: 1\n---\n\n## A {#a}\n\n1\n\n## B {#a}\n\n2\n";
    std::fs::write(d.path().join("doc.md"), twice).unwrap();
    let r = export(&d, "copy.md", false, false);
    assert_eq!(r.code, 7, "{}", r.err);
    assert!(!d.path().join("copy.md").exists());
}

#[test]
fn a_free_name_is_not_the_name_of_anything() {
    let d = setup("folio");
    let file = d.path().join("doc.md");
    let name = |p: &Path| host::copy::free_name(p).file_name().unwrap().to_owned();
    assert_eq!(name(&file), "doc.clean.md");
    std::fs::write(d.path().join("doc.clean.md"), "").unwrap();
    assert_eq!(name(&file), "doc.clean-2.md");
}

#[cfg(feature = "window")]
mod window {
    use std::path::PathBuf;

    use super::common::window::Win;
    use super::*;

    /// The window with the system's dialog open.
    fn choosing(d: &Sandbox, options: bool, discussion: bool) -> Win {
        let mut w = Win::of_file(&d.doc("doc.md"), (1100.0, 1200.0));
        w.press("clean-copy");
        if options {
            w.press("copy-options");
        }
        if discussion {
            w.press("copy-discussion");
        }
        w.press("copy-choose");
        w
    }

    fn choose(w: &mut Win, to: Option<PathBuf>) {
        w.rt.resolve_file_dialog(to).unwrap();
        w.rest();
    }

    #[rstest]
    fn the_window_writes_the_same_copy_as_the_command(
        #[values("folio", "plain")] format: &str,
        #[values(false, true)] options: bool,
        #[values(false, true)] discussion: bool,
    ) {
        let d = setup(format);
        let mut before = tree(&d.path());
        let mut w = choosing(&d, options, discussion);
        let (_, asked) = w.rt.file_dialog().unwrap();
        assert_eq!(asked.directory.as_ref(), Some(&d.path()));
        assert_eq!(asked.file_name.as_deref(), Some("doc.clean.md"));
        choose(&mut w, Some(d.path().join("copy.md")));
        assert!(w.says("copy-saved").contains("copy.md"), "{}", w.says("copy-panel"));
        let want = expected(format, options, discussion);
        before.push(("copy.md".into(), Some(want.into())));
        before.sort();
        assert_eq!(tree(&d.path()), before);
    }

    #[rstest]
    fn a_cancelled_dialog_writes_nothing(#[values("folio", "plain")] format: &str) {
        let d = setup(format);
        let before = tree(&d.path());
        let mut w = choosing(&d, false, false);
        choose(&mut w, None);
        assert!(!w.has("copy-saved") && !w.has("copy-error"));
        assert_eq!(tree(&d.path()), before);
    }

    #[rstest]
    #[case::a_file_that_is_there("there.md")]
    #[case::the_document("doc.md")]
    #[case::no_such_folder("no/copy.md")]
    fn a_refused_copy_says_why_and_changes_nothing(#[case] to: &str, #[values("folio", "plain")] format: &str) {
        let d = setup(format);
        std::fs::write(d.path().join("there.md"), "mine").unwrap();
        let before = tree(&d.path());
        let mut w = choosing(&d, false, false);
        choose(&mut w, Some(d.path().join(to)));
        assert!(
            w.says("copy-error").contains("nothing is written"),
            "{}",
            w.says("copy-panel")
        );
        assert!(!w.has("copy-saved"));
        assert_eq!(tree(&d.path()), before);
    }
}
