//! Every drawn text is selectable, or stands here with the reason why not.

use std::collections::BTreeSet;
use std::path::Path;

use rstest::rstest;

use crate::held::MediaWin;
use crate::scenes;

/// Texts that are not selected: a part of the path, the words (empty: any), the reason.
const NOT_READ: [(&str, &str, &str); 6] = [
    ("/rec-", "рекомендую", "a mark beside the option"),
    ("/letter-", "", "the letter of an option whose name is longer"),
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

/// The modules that draw a `say::label` or a badge, texts with no selection.
const LABELS: [(&str, &str); 7] = [
    ("blocks.rs", "a badge beside the heading: a mark of the block"),
    (
        "changes/view.rs",
        "the badge «Удалён» is a mark beside the words of the block",
    ),
    (
        "footer.rs",
        "a row of what holds Done is a button that leads to its place",
    ),
    (
        "media/frame.rs",
        "the language stands in the bar of the code, beside its buttons",
    ),
    (
        "option_row.rs",
        "«Рекомендую» and the letter in the circle are marks beside the option",
    ),
    ("panels.rs", "a row of the outline is a button that leads to its place"),
    ("pick.rs", "the words of the button «Свой вариант…»"),
];

/// Without the signs that keep the direction and the space around inline code: they are not copied.
fn plain(t: &str) -> String {
    t.replace(['\u{2066}', '\u{2069}', '\u{202f}'], "").trim().to_owned()
}

/// Drags over the text drawn at `rect` with the pointer, as a person does; what is selected then.
/// `None`: something else is at its first letter.
fn dragged(m: &mut MediaWin, path: &str, [x, y, w, h]: [f32; 4]) -> Option<String> {
    let edge = (h / 2.0).min(8.0);
    let (from, to) = ((x + 1.0, y + edge), (x + w - 1.0, y + h - edge));
    let there = m.w.rt.element_at(from.0, from.1)?;
    if !there.path().starts_with(path) {
        return None;
    }
    m.w.rt.pointer_move(from.0, from.1);
    m.w.rt.pointer_down(from.0, from.1);
    m.w.rt
        .pointer_move(f32::midpoint(from.0, to.0), f32::midpoint(from.1, to.1));
    m.w.rt.pointer_move(to.0, to.1);
    m.w.rt.pointer_up(to.0, to.1);
    m.frames(1);
    m.w.rt.selected_text()
}

fn known(path: &str, t: &str) -> bool {
    let mut all = NOT_READ.iter();
    all.any(|(part, words, _)| path.contains(part) && (words.is_empty() || *words == t))
}

/// The path and the words of each text on the page that the pointer cannot select whole, and that is
/// not [`known`]: a press on one of those may do something.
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
        // The kit's button draws its words under this key; a mark and a link are parts of a text;
        // a field has a selection of its own.
        if e.exiting
            || matches!(e.role, "mark" | "link" | "textbox")
            || e.path.ends_with("/label")
            || known(&e.path, &t)
        {
            continue;
        }
        // The bar of the last selection could stand over this text: one frame hears of the end of the
        // selection, the next one draws without the bar.
        m.w.rt.update(|_, tx| tx.clear_text_selection());
        m.frames(2);
        // An item of a list is copied with its mark.
        let whole = dragged(m, &e.path, e.rect).is_some_and(|s| plain(&s).contains(&plain(&t)));
        if !whole {
            out.push((format!("{} {}", e.role, e.path), t));
        }
    }
    out
}

#[rstest]
#[case::full(scenes::full())]
#[case::beside(scenes::beside())]
#[case::changed(scenes::changed())]
#[case::edited(scenes::edited())]
#[case::plain(scenes::plain())]
fn every_text_on_the_page_can_be_selected(#[case] mut m: MediaWin) {
    let left = unselectable(&mut m);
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
            // The kit's Markdown is not selectable by itself, and a disabled element has no menu for selected words.
            for (what, instead) in [("Markdown::new", "say::markdown"), (".disabled(true)", "words alone")] {
                assert!(!code.contains(what), "{name} has {what}: take {instead}");
            }
            if code.contains("Badge::new") || code.contains("say::label") || code.contains("say::{label,") {
                labels.insert(name);
            }
        }
    }
    let listed: BTreeSet<String> = LABELS.iter().map(|(f, _)| f.to_string()).collect();
    assert_eq!(labels, listed, "a text with no selection has its reason in LABELS");
}
