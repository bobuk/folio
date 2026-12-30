//! Narrow windows and large text: long words break, controls stay in the column, and a wide
//! table scrolls inside itself.

use folio_ui::{Lang, Saved};
use rstest::rstest;

use super::*;

const LONG: &str = "Donaudampfschifffahrtsgesellschaftskapitänsmützenabzeichenverordnungsblatt";

/// Each part: a long word, a long link, and a table wider than any of the tested windows.
fn wide() -> Document {
    let cell = "words that need some room";
    let part = |name: &str| {
        let row = |c: &str| format!("|{}", format!(" {c} |").repeat(6));
        format!(
            "{name} {LONG} [link](https://example.com/{name})\n\n{}\n{}\n{}\n\n- `{LONG}`",
            row("head"),
            row("---"),
            row(cell)
        )
    };
    let mut d = decision(
        &part("question"),
        vec![
            option(&part("first"), &part("one")),
            option(&part("second"), &part("two")),
        ],
    );
    d.reason = part("reason");
    let own = Op::person(Kind::Own {
        block: "store".into(),
        text: part("own"),
        base: None,
    });
    apply(&document(d), own, &Policy::standalone()).unwrap().document
}

fn page(width: f32, size: u32) -> Win {
    let host = MemoryHost::new(wide(), Policy::standalone()).with_decision_parts();
    host.set_look(Some(Saved {
        size,
        lang: "en".into(),
        ..Saved::default()
    }));
    let mut w = open(host, None, (width, 6000.0));
    assert_eq!(w.rt.state.lang(), Lang::En);
    w.settle();
    w
}

const DRAWN: [(PartKind, Option<usize>); 7] = [
    (PartKind::Question, None),
    (PartKind::OptionLabel, Some(0)),
    (PartKind::OptionText, Some(0)),
    (PartKind::OptionLabel, Some(1)),
    (PartKind::OptionText, Some(1)),
    (PartKind::Own, None),
    (PartKind::Reason, None),
];

fn apart(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] + a[2] <= b[0] + 0.5 || b[0] + b[2] <= a[0] + 0.5 || a[1] + a[3] <= b[1] + 0.5 || b[1] + b[3] <= a[1] + 0.5
}

#[rstest]
fn nothing_of_a_decision_leaves_the_column(#[values(360.0, 640.0)] width: f32, #[values(13, 20)] size: u32) {
    let w = page(width, size);
    let [x, _, column, _] = w.rect("column");
    let inside = |r: [f32; 4]| r[0] >= x - 0.5 && r[0] + r[2] <= x + column + 0.5;
    assert!(x >= 0.0 && x + column <= width);
    let mut checked = 0;
    for e in w.rt.elements() {
        // What is in a table moves inside it; the table's own box is checked.
        let table = e.path.contains("/b1/#0") && e.path.contains("/part-");
        if e.path.contains("/block-store") && !table {
            assert!(inside(e.rect), "{} {:?}", e.path, e.rect);
            checked += 1;
        }
    }
    assert!(checked > 60, "{checked}");
    // The words of an option stay in its own row, beside its circle; so does the advice.
    for i in 0..2 {
        let [left, top, width, height] = w.rect(&format!("opt-store-{i}"));
        let letter = w.rect(&format!("letter-store-{i}"));
        let mut parts = vec![key(PartKind::OptionLabel, Some(i)), key(PartKind::OptionText, Some(i))];
        parts.extend((i == 0).then(|| "rec-store-0".to_owned()));
        for part in parts {
            let r = w.rect(&part);
            assert!(r[0] > letter[0] + letter[2], "{part} is under the letter");
            assert!(r[0] + r[2] <= left + width + 0.5, "{part}");
            assert!(r[1] >= top && r[1] + r[3] <= top + height + 0.5, "{part}");
        }
    }
    // The ends of the words, not only their boxes: the long word goes on on the next line.
    let line =
        w.rt.elements()
            .iter()
            .find(|e| e.path.ends_with("part-reason-x-store/b0"))
            .unwrap()
            .rect[3];
    for (kind, option) in DRAWN {
        let (a, b) = w.ends(&key(kind, option), LONG, 0);
        assert!(a.0 >= x && b.0 <= x + column, "{kind}: {a:?} {b:?}");
        let code = w.ends(&key(kind, option), LONG, 1);
        assert!(code.0.0 >= x && code.1.0 <= x + column, "{kind}: {code:?}");
    }
    assert!(width > 360.0 || line > 2.0 * size as f32, "a long word did not break");
}

#[rstest]
fn the_parts_and_the_controls_of_a_decision_do_not_cover_each_other(
    #[values(360.0, 640.0)] width: f32,
    #[values(13, 20)] size: u32,
) {
    let mut w = page(width, size);
    let mut boxes: Vec<String> = DRAWN.iter().map(|&(k, o)| key(k, o)).collect();
    boxes.extend(["rec-store-0", "own-edit-store", "ask-store"].map(String::from));
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            assert!(
                apart(w.rect(a), w.rect(b)),
                "{a} {:?} covers {b} {:?}",
                w.rect(a),
                w.rect(b)
            );
        }
    }
    // And what is on top where they are is themselves.
    for k in ["own-edit-store", "ask-store"] {
        let (x, y) = w.rt.find(k).unwrap();
        let top = w.rt.elements_at(x, y);
        assert!(top.iter().any(|p| p.key() == Some(k)), "{k} is covered");
    }
    w.press("own-edit-store");
    assert!(w.rt.state.editor.is_some());
}

#[rstest]
fn a_wide_table_scrolls_inside_itself(#[values(360.0, 640.0)] width: f32, #[values(13, 20)] size: u32) {
    let mut w = page(width, size);
    let column = w.rect("column");
    for (kind, option) in DRAWN {
        let part = key(kind, option);
        let at = |w: &Win, end: &str| {
            let els = w.rt.elements();
            let mut found = els
                .iter()
                .filter(|e| e.path.contains(&format!("/{part}/")) && e.path.ends_with(end));
            found.next().unwrap_or_else(|| panic!("no {end} in {part}")).rect
        };
        let (frame, table) = (at(&w, "/b1"), at(&w, "/b1/#0"));
        assert!(
            table[2] > frame[2] + 50.0,
            "the table is not wide: {table:?} in {frame:?}"
        );
        let words = at(&w, "/b0");
        w.rt.wheel_xy(frame[0] + 20.0, frame[1] + frame[3] / 2.0, -5000.0, 0.0);
        w.settle();
        let last = at(&w, "/b1/#0/r0/c5");
        let (end, edge) = (last[0] + last[2], frame[0] + frame[2]);
        assert!(
            (end - edge).abs() < 2.0,
            "its last cell does not end at the edge: {end} {edge}"
        );
        assert_eq!(at(&w, "/b1"), frame, "the table's box moved");
        assert_eq!(at(&w, "/b0"), words, "the words moved with the table");
        assert_eq!(w.rect("column"), column, "the page became wider");
    }
    // Moved under them, the tables still leave the controls to the pointer.
    for k in ["own-edit-store", "ask-store"] {
        let (x, y) = w.rt.find(k).unwrap();
        assert!(
            w.rt.elements_at(x, y).iter().any(|p| p.key() == Some(k)),
            "{k} is covered"
        );
    }
}
