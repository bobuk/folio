//! Every drawn text is selectable, or stands here with the reason why not.

use std::collections::BTreeSet;
use std::path::Path;

use rstest::rstest;

use crate::held::MediaWin;
use crate::scenes;

/// Texts that are not selected: a part of the path, the words (empty: any), the reason.
const NOT_READ: [(&str, &str, &str); 5] = [
    ("/rec-", "рекомендую", "a mark beside the option"),
    ("/own-", "Свой вариант…", "the words of a button"),
    (
        "/outline-list/outline-",
        "",
        "a button that leads to its place, where the words can be selected",
    ),
    (
        "/media-",
        "rust",
        "the language in the bar of the code, beside its buttons",
    ),
    ("/i", "•", "a list's own mark: it is copied with the words of its item"),
];

/// The modules that draw a `say::label`, a text with no selection.
const LABELS: [(&str, &str); 4] = [
    ("decision.rs", "«Рекомендую» is a mark beside the option"),
    (
        "media/frame.rs",
        "the language stands in the bar of the code, beside its buttons",
    ),
    ("panels.rs", "a row of the outline is a button that leads to its place"),
    ("pick.rs", "the words of the button «Свой вариант…», and the same mark"),
];

/// Without the signs that keep the direction and the space around inline code: they are not copied.
fn plain(t: &str) -> String {
    t.replace(['\u{2066}', '\u{2069}', '\u{202f}'], "").trim().to_owned()
}

/// The path and the words of each text on the page that the pointer cannot select.
fn unselectable(m: &mut MediaWin) -> Vec<(String, String)> {
    let els = m.w.rt.elements();
    let mut out = Vec::new();
    for e in &els {
        let Some(t) = e
            .text
            .clone()
            .filter(|t| !t.trim().is_empty() && e.text_style.is_some())
        else {
            continue;
        };
        // The kit's button draws its words under this key; a mark and a link are parts of a text.
        if e.exiting || matches!(e.role, "mark" | "link") || e.path.ends_with("/label") {
            continue;
        }
        let (path, end) = (e.path.clone(), t.len());
        m.w.rt.update(|_, tx| tx.clear_text_selection());
        m.w.rt.update(move |_, tx| tx.select_text(path, 0..end));
        m.frames(1);
        // An item of a list is copied with its mark.
        if !m.w.rt.selected_text().is_some_and(|s| plain(&s).contains(&plain(&t))) {
            out.push((format!("{} {}", e.role, e.path), t));
        }
    }
    out
}

#[rstest]
#[case::full(scenes::full())]
#[case::beside(scenes::beside())]
#[case::changed(scenes::changed())]
#[case::plain(scenes::plain())]
fn every_text_on_the_page_can_be_selected(#[case] mut m: MediaWin) {
    let mut left = unselectable(&mut m);
    let known = |path: &str, t: &str| {
        let mut all = NOT_READ.iter();
        all.any(|(part, words, _)| path.contains(part) && (words.is_empty() || *words == t))
    };
    left.retain(|(path, t)| !known(path, t));
    assert!(left.is_empty(), "not selectable, and no reason why:\n{left:#?}");
}

/// The pages above cannot have every state of the window; its code says the rest.
#[test]
fn no_module_draws_words_past_the_selectable_text() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut folders = vec![src.clone()];
    let mut labels = BTreeSet::new();
    while let Some(dir) = folders.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.strip_prefix(&src).unwrap().to_str().unwrap().replace('\\', "/");
            if name == "say.rs" || path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap();
            for uses in code.split("use rune::").skip(1).map(|u| u.split(';').next().unwrap()) {
                let mut names = uses.split(|c: char| !(c.is_alphanumeric() || c == '_'));
                assert!(
                    !names.any(|n| n == "text" || n == "rich_text"),
                    "{name} draws rune's text: take say::text"
                );
            }
            assert!(
                !code.contains("rune::text("),
                "{name} draws rune's text: take say::text"
            );
            if code.contains("say::label") || code.contains("say::{label,") {
                labels.insert(name);
            }
        }
    }
    let listed: BTreeSet<String> = LABELS.iter().map(|(f, _)| f.to_string()).collect();
    assert_eq!(labels, listed, "a text with no selection has its reason in LABELS");
}
