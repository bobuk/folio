//! Links in the words (SPEC §7): a written link, and a place in a file the text names —
//! `a.rs:12`, `crates/x/y.rs:10-20`, also in backticks, and a path in backticks
//! (`crates/x/y.rs`). Ported from CM.app's `file_ref.rs` (files#04): the last part of a path
//! has an extension that starts with a letter, so `localhost:8080`, `127.0.0.1:80` and
//! `http(s)://` addresses are never places. The words keep their source: rune's Markdown
//! finds the places in its runs, so selections and painted quotes stay where they were.

use std::ops::Range;

use rune::{PointerPress, Tx};
use rune_kit::{Markdown, TextLink};

use crate::win::Window;

/// A place in a file: its path as written (from the root of the project) and its lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    pub path: String,
    /// From 1; `None` for a bare path.
    pub line: Option<u32>,
    /// The last line of a range `10-20`.
    pub end: Option<u32>,
}

/// What a press on a link in the words opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// A place in a file the text names.
    File(FileRef),
    /// A written link: its destination as written.
    Url(String),
}

/// The scheme of the destinations folio gives to places in files.
const SCHEME: &str = "folio-path:";

impl FileRef {
    /// The place as it is written: `path`, `path:line` or `path:line-end`.
    pub fn written(&self) -> String {
        match (self.line, self.end) {
            (Some(l), Some(e)) => format!("{}:{l}-{e}", self.path),
            (Some(l), None) => format!("{}:{l}", self.path),
            _ => self.path.clone(),
        }
    }

    fn target(&self) -> String {
        format!("{SCHEME}{}", self.written())
    }
}

impl Link {
    /// The link of a destination: a place folio found, else the destination as written.
    pub fn of(url: &str) -> Link {
        url.strip_prefix(SCHEME)
            .and_then(|w| code_place(w).filter(|r| r.written() == w))
            .map_or_else(|| Link::Url(url.to_owned()), Link::File)
    }
}

fn path_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"_./-".contains(&b)
}

/// The path is one of a file: relative, not an address, and its last part has an extension
/// that starts with a letter.
fn file_path(p: &str) -> bool {
    if p.starts_with('/') || p.starts_with("www.") || p.ends_with('/') || p.contains("//") {
        return false;
    }
    let name = p.rsplit('/').next().unwrap_or(p);
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    ext.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && ext.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Digits at byte `at` of `b`: their value and where they end. At most 9 digits.
fn number(b: &[u8], at: usize) -> Option<(u32, usize)> {
    let end = (at..b.len()).find(|&i| !b[i].is_ascii_digit()).unwrap_or(b.len());
    if end == at || end - at > 9 {
        return None;
    }
    std::str::from_utf8(&b[at..end]).ok()?.parse().ok().map(|n| (n, end))
}

/// The place that starts at byte `s` of `t` (where a run of path characters starts).
fn at(t: &str, s: usize) -> Option<(Range<usize>, FileRef)> {
    let b = t.as_bytes();
    let pe = (s..b.len()).find(|&i| !path_byte(b[i])).unwrap_or(b.len());
    let path = &t[s..pe];
    if b.get(pe) != Some(&b':') || !file_path(path) {
        return None;
    }
    let (line, mut end_at) = number(b, pe + 1)?;
    if line == 0 {
        return None;
    }
    let mut end = None;
    if b.get(end_at) == Some(&b'-')
        && let Some((e, i)) = number(b, end_at + 1)
        && e >= line
    {
        end = Some(e);
        end_at = i;
    }
    if b.get(end_at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
        return None;
    }
    let path = path.strip_prefix("./").unwrap_or(path).to_owned();
    let line = Some(line);
    Some((s..end_at, FileRef { path, line, end }))
}

/// Every `path:line` of `t`, in order, with its bytes.
pub fn find(t: &str) -> Vec<(Range<usize>, FileRef)> {
    let b = t.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if !path_byte(b[i]) {
            i += 1;
            continue;
        }
        let run_end = (i..b.len()).find(|&j| !path_byte(b[j])).unwrap_or(b.len());
        // Not after a scheme's `:`, a user's `@` or an escape.
        let before = i.checked_sub(1).map(|j| b[j]);
        let free = !matches!(before, Some(b':' | b'@' | b'\\' | b'%' | b'#' | b'='));
        match at(t, i).filter(|_| free) {
            Some(f) => {
                i = f.0.end;
                out.push(f);
            }
            None => i = run_end.max(i + 1),
        }
    }
    out
}

/// The place inline code names: exactly one `path:line`, or a path of a file in a folder
/// (`crates/x/y.rs`; a bare `y.rs` stays code).
pub fn code_place(code: &str) -> Option<FileRef> {
    let code = code.trim();
    if let Some((r, f)) = find(code).into_iter().next() {
        return (r == (0..code.len())).then_some(f);
    }
    let path = code.strip_prefix("./").unwrap_or(code);
    (path.contains('/') && path.bytes().all(path_byte) && file_path(path)).then(|| FileRef {
        path: path.to_owned(),
        line: None,
        end: None,
    })
}

/// The menu of the right button on `link`: Open and Copy.
pub(crate) fn menu(s: &Window, link: Link, at: PointerPress, tx: &mut Tx) {
    let menu = crate::selection::link_menu(s, &link);
    tx.popup_menu(menu, at, move |s: &mut Window, picked, tx| match picked {
        Some("link-open") => s.follow(&link, tx),
        Some("link-copy") => tx.copy(match &link {
            Link::File(f) => f.written(),
            Link::Url(url) => url.clone(),
        }),
        Some(id) => crate::selection::picked(s, id, tx),
        None => {}
    });
}

/// `md` with its places in files as links, and a press on any link through
/// [`Window::follow`] (the host's parts first, then folio's default).
pub fn wire(md: Markdown, color: rune::Color) -> Markdown {
    md.text_links(0u8, |run: &str| {
        find(run)
            .into_iter()
            .map(|(r, f)| TextLink::new(r, f.target()))
            .collect()
    })
    .code_link(color, |code| code_place(code).map(|f| f.target()))
    .on_link_tx(|s: &mut Window, url: &str, tx: &mut Tx| s.follow(&Link::of(url), tx))
    .on_link_secondary(|s: &mut Window, url: &str, at: PointerPress, tx: &mut Tx| menu(s, Link::of(url), at, tx))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;

    fn r(path: &str, line: u32, end: Option<u32>) -> FileRef {
        FileRef {
            path: path.into(),
            line: Some(line),
            end,
        }
    }

    fn one(t: &str) -> Option<FileRef> {
        let t = t.trim().trim_matches('`');
        let (range, f) = find(t).into_iter().next()?;
        (range == (0..t.len())).then_some(f)
    }

    #[rstest]
    #[case("a.rs:12", r("a.rs", 12, None))]
    #[case("crates/x/y.rs:10-20", r("crates/x/y.rs", 10, Some(20)))]
    #[case("`crates/cm-app/src/lib.rs:4`", r("crates/cm-app/src/lib.rs", 4, None))]
    #[case("./docs/guide.md:3", r("docs/guide.md", 3, None))]
    #[case(".gitignore:2", r(".gitignore", 2, None))]
    fn places_in_files_are_found(#[case] t: &str, #[case] want: FileRef) {
        assert_eq!(one(t), Some(want));
    }

    #[rstest]
    #[case("localhost:8080")]
    #[case("127.0.0.1:80")]
    #[case("https://x:1")]
    #[case("http://example.com/a.rs:12")]
    #[case("a.rs:0")]
    #[case("a.rs:12abc")]
    #[case("Makefile:3")]
    #[case("v1.2.3:4")]
    #[case("/etc/hosts.conf:1")]
    fn addresses_and_versions_are_not_places(#[case] t: &str) {
        assert_eq!(find(t), Vec::new(), "{t}");
    }

    #[test]
    fn places_in_a_sentence_are_found_in_order() {
        let t = "See a.rs:12, then `b/c.md:3-1` and x.toml:5:9.";
        let got: Vec<FileRef> = find(t).into_iter().map(|f| f.1).collect();
        assert_eq!(
            got,
            vec![r("a.rs", 12, None), r("b/c.md", 3, None), r("x.toml", 5, None)]
        );
    }

    #[rstest]
    #[case("src/x.rs:12", Some(r("src/x.rs", 12, None)))]
    #[case("crates/x/y.rs", Some(FileRef { path: "crates/x/y.rs".into(), line: None, end: None }))]
    #[case("y.rs", None)]
    #[case("cargo test", None)]
    #[case("a.rs:12 b.rs:3", None)]
    fn inline_code_names_a_place_when_it_is_one(#[case] code: &str, #[case] want: Option<FileRef>) {
        assert_eq!(code_place(code), want);
    }

    #[rstest]
    #[case("folio-path:src/x.rs:12", Link::File(r("src/x.rs", 12, None)))]
    #[case("folio-path:a/b.md:3-9", Link::File(r("a/b.md", 3, Some(9))))]
    #[case("https://example.com", Link::Url("https://example.com".into()))]
    #[case("folio-path:nothing", Link::Url("folio-path:nothing".into()))]
    fn a_destination_is_a_place_or_a_written_link(#[case] url: &str, #[case] want: Link) {
        assert_eq!(Link::of(url), want);
    }

    proptest! {
        #[test]
        fn any_path_and_line_is_found_and_goes_back_to_its_link(
            dirs in prop::collection::vec("[a-z][a-z0-9_-]{0,8}", 0..4),
            name in "[a-zA-Z_][a-zA-Z0-9_-]{0,10}",
            ext in "[a-z][a-z0-9]{0,4}",
            line in 1u32..100_000,
            ticks in any::<bool>(),
        ) {
            let mut path = dirs.join("/");
            if !path.is_empty() { path.push('/'); }
            path.push_str(&format!("{name}.{ext}"));
            let q = if ticks { "`" } else { "" };
            let t = format!("look at {q}{path}:{line}{q} please");
            let f = find(&t);
            prop_assert_eq!(f.len(), 1);
            prop_assert_eq!(&f[0].1, &r(&path, line, None));
            prop_assert_eq!(&t[f[0].0.clone()], format!("{path}:{line}"));
            prop_assert_eq!(Link::of(&f[0].1.target()), Link::File(f[0].1.clone()));
        }

        #[test]
        fn any_text_gives_places_on_char_boundaries(t in "\\PC{0,80}") {
            for (range, f) in find(&t) {
                prop_assert!(t.is_char_boundary(range.start) && t.is_char_boundary(range.end));
                prop_assert!(t[range].contains(&f.path));
            }
        }
    }
}
