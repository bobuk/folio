//! The file host turns on the outline, the search and the way to what waits, and none of them
//! writes: the file stays the same byte for byte, and so does the event log.
#![cfg(feature = "window")]

mod common;

use std::path::Path;

use folio::window::FileHost;
use folio_ui::{Host, Options, Window};
use rune::{App, Env, Key, KeyEvent, Mods, Runtime};

/// A file of an older folio: unknown fields, comments, CRLF and several alphabets.
const DOC: &str = "---\nfolio: 1\ntitle: Старый план\nstate: open\nowner_team: синяя # не наше поле\n---\n\n\
<!-- заметка для людей -->\n\n\
## Цель {#goal .wide colour=teal}\n\nХраним план рядом с кодом — «як є», naïve café, 計画.\n\n\
## Выбор {#store .decision waits=scope}\n\nГде хранить?\n\n- [ ] **файл** рядом с кодом\n- [ ] **база** отдельно\n\n\
## Конец {#end}\n\nПосле выбора.\n";

fn bytes(p: &Path) -> Vec<u8> {
    std::fs::read(p).unwrap_or_default()
}

struct Win {
    rt: Runtime<Window>,
    t: f64,
}

impl Win {
    fn settle(&mut self) {
        self.t += 2.0;
        self.rt.frame(self.t);
    }

    fn key(&mut self, key: Key, shift: bool) {
        let cmd = matches!(key, Key::Command(_));
        let mods = Mods {
            cmd,
            shift,
            ..Default::default()
        };
        self.rt.key(KeyEvent { key, mods });
        self.settle();
        self.settle();
    }

    fn press(&mut self, key: &str) {
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle();
    }

    fn focus(&self) -> Option<String> {
        self.rt.elements().into_iter().find(|e| e.focused)?.key
    }

    fn text(&self, key: &str) -> Option<String> {
        self.rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))?
            .text
    }
}

#[test]
fn navigation_keeps_legacy_file_and_event_log_unchanged() {
    let d = common::sandbox();
    let file = d.doc("старый.md");
    std::fs::write(&file, DOC.replace('\n', "\r\n")).unwrap();
    let log = folio::host::Paths::of(&file).events();
    let before = (bytes(&file), bytes(&log), log.exists());

    let host = FileHost::new(&file);
    assert!(host.outline() && host.search() && host.attention());
    let rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(host, Options::default(), || 1_000_000))
        .headless_runtime((960.0, 860.0), Env::new(true, 1.0));
    let mut w = Win { rt, t: 0.0 };
    w.settle();
    w.settle();

    w.key(Key::Command('o'), true);
    w.press("outline-block-end");
    assert_eq!(w.focus().as_deref(), Some("block-end"));
    w.key(Key::Command('f'), false);
    w.key(Key::Text("РЯДОМ С КОДОМ".into()), false);
    assert_eq!(w.text("search-count").as_deref(), Some("1/2"));
    w.key(Key::Enter, false);
    assert_eq!(w.text("search-count").as_deref(), Some("2/2"));
    w.key(Key::Escape, false);
    w.key(Key::Command('j'), true);
    assert_eq!(w.focus().as_deref(), Some("decision-store"));
    w.key(Key::Command('d'), false);
    w.key(Key::Command('/'), false);
    w.key(Key::Escape, false);

    assert_eq!((bytes(&file), bytes(&log), log.exists()), before);
    w.press("opt-store-0");
    // The choice waits until a second click can no longer come.
    w.settle();
    assert_ne!(
        bytes(&log),
        before.1,
        "a choice is written, so the test reads the right log"
    );
}

/// The words of `text` with every run of spaces and line ends as one space.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn window_design_describes_explicit_completion() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = |name: &str| flat(&std::fs::read_to_string(root.join(name)).unwrap());
    let says: [(&str, &[&str]); 4] = [
        (
            "SPEC.md",
            &[
                "**Done closes the window**",
                "the window stays with the reason",
                "A document that was done as the window opened is there to read",
                "for 10 s (`completion::STAY`)",
                "«Готово» alone does not open it",
                "It is closed in every new window",
                "From 1140 pt of width",
            ],
        ),
        (
            "docs/commands.md",
            &[
                "Done saves and closes the window",
                "**Open again**",
                "**Done and tasks…**",
                "**Remaining N**",
            ],
        ),
        ("README.md", &["⌘D is Done and closes the window"]),
        // The whole file: a release moves the entry under its version.
        (
            "CHANGELOG.md",
            &[
                "Done closes the window, by the button and by ⌘D",
                "The tasks open only when you ask",
            ],
        ),
    ];
    for (name, all) in says {
        let text = file(name);
        for words in all {
            assert!(text.contains(words), "{name} does not say `{words}`");
        }
    }
    assert!((folio_ui::completion::STAY - 10.0).abs() < f64::EPSILON);
    // The rules that are over.
    for old in ["The preview** opens after Done", "From 900 pt of width it stands"] {
        assert!(!file("SPEC.md").contains(old), "SPEC.md still says `{old}`");
    }
}
