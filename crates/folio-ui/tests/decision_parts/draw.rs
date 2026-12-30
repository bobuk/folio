//! How the parts look: the page's own body text in every theme, mode and size, and the signs of
//! the state that do not need colour.

use folio_ui::{Lang, Look, Mode, Saved, ThemeId};
use rune::ElementInfo;

use super::*;

/// The page's look in `mode` and `size`.
fn look(theme: ThemeId, mode: Mode, size: u32) -> (Saved, Look) {
    let saved = Saved {
        theme,
        mode,
        size,
        lang: "en".into(),
    };
    (saved, Look::new(theme, mode == Mode::Dark, size, Lang::En))
}

/// The drawn words of a part: no marks of a list, no boxes of links.
fn texts(w: &Win, part: &str) -> Vec<ElementInfo> {
    let els = w.rt.elements();
    let of = |e: &ElementInfo| e.path.split('/').any(|p| p == part) && !e.path.contains("#link");
    let words = |e: &ElementInfo| e.text.as_deref().is_some_and(|t| t != "•");
    els.into_iter().filter(|e| of(e) && words(e)).collect()
}

#[test]
fn every_part_is_in_the_body_text_of_the_look_and_follows_it_live() {
    let mut w = opened(store(true));
    for mode in [Mode::Light, Mode::Dark, Mode::Light] {
        for size in folio_ui::folio_look::SIZES {
            let (saved, look) = look(ThemeId::Cm, mode, size);
            w.host.set_look(Some(saved));
            w.settle();
            let body = look.page.text.body;
            for (kind, option, name) in PARTS {
                let texts = texts(&w, &key(kind, option));
                assert_eq!(texts.len(), 7, "{name}: a paragraph, two items, four cells");
                for e in texts {
                    let t = e.text_style.unwrap();
                    assert_eq!(
                        (t.size, t.line_height),
                        (body.size, body.line_height),
                        "{name} {:?}",
                        e.text
                    );
                    assert_eq!(e.text_color, Some(look.k.c.text_base), "{name} {:?} {mode:?}", e.text);
                }
            }
        }
    }
}

#[test]
fn markdown_is_drawn_as_markdown_in_every_part() {
    let w = opened(store(true));
    for (kind, option, name) in PARTS {
        let says = w.says(&key(kind, option));
        assert!(!says.contains(['*', '`', '|', '[']), "{name}: {says}");
        let all = ["bold", "code", "guide", "first notes", "second notes", "cell"];
        assert!(all.iter().all(|t| says.contains(t)), "{name}: {says}");
        assert_eq!(says.matches('•').count(), 2, "{name}");
    }
}

/// The circle of a row is full: the option is chosen. A screen reader hears it as «selected».
fn full(w: &Win, row: &str) -> bool {
    let els = w.rt.elements();
    let of = |e: &&ElementInfo| e.path.contains(&format!("/{row}/")) && e.rect[2] == e.rect[3] && e.radius > 0.0;
    let circle = els.iter().find(of).expect("a circle");
    assert!(
        circle.fill.a > 0.0 || circle.border_color.is_some(),
        "{row}: nothing is drawn"
    );
    circle.fill.a > 0.0
}

#[test]
fn the_state_is_read_with_no_colour() {
    for mode in [Mode::Light, Mode::Dark] {
        let mut d = store(false);
        let Content::Decision(dec) = &mut d.blocks[0].content else {
            unreachable!()
        };
        dec.waits = Some(folio_core::WaitReason::Irreversible);
        let mut w = opened(d);
        w.host.set_look(Some(look(ThemeId::Cm, mode, 15).0));
        w.settle();
        assert!(w.has("waits-store"), "nothing says that it waits");
        assert!(!w.says("waits-store").is_empty());
        assert_eq!(w.says("rec-store-0"), "recommended");
        assert!(!w.has("rec-store-1"));
        assert_eq!((full(&w, "opt-store-0"), full(&w, "opt-store-1")), (true, false));
        w.click_at(w.middle(&key(PartKind::OptionText, Some(1)), "second", 0));
        assert_eq!((full(&w, "opt-store-0"), full(&w, "opt-store-1")), (false, true));
        assert!(!w.has("waits-store"));
        assert_eq!(w.says("rec-store-0"), "recommended", "still the agent's advice");
    }
}
