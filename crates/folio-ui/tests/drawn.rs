//! How the page draws: each element's fill, border, radius, padding, gap and text style. The
//! snapshots were taken before a host could change the page's look, so they hold folio's own
//! window to the values it had. No size that depends on measured text is in them.

mod common;

use common::*;
use folio_core::{Document, Kind, Op, Policy};
use folio_ui::{Host, LookChoice, MemoryHost, Mode, Writes, sample};
use rune::{Color, Key};

fn hex(c: Color) -> String {
    // The channels are linear; as sRGB, two dark colours stay apart.
    let srgb = |x: f32| {
        if x <= 0.0031308 {
            x * 12.92
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        }
    };
    let [r, g, b, a] = [srgb(c.r), srgb(c.g), srgb(c.b), c.a].map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("{r:02x}{g:02x}{b:02x}{a:02x}")
}

/// One line for each element, in drawing order; only what it sets.
fn drawn(w: &Win) -> String {
    let mut out = Vec::new();
    for e in w.rt.elements() {
        let mut l = e.key.clone().unwrap_or_else(|| format!("({})", e.role));
        if e.fill.a > 0.0 {
            l += &format!(" fill={}", hex(e.fill));
        }
        if let Some(c) = e.border_color.filter(|c| c.a > 0.0) {
            l += &format!(" border={}", hex(c));
        }
        if e.radius > 0.0 {
            l += &format!(" radius={}", e.radius);
        }
        if e.inset != [0.0; 4] {
            l += &format!(" inset={:?}", e.inset);
        }
        if let Some(gap) = e.layout.map(|f| f.gap).filter(|g| *g != [0.0; 2]) {
            l += &format!(" gap={}", gap[0]);
        }
        if let Some(c) = e.text_color {
            l += &format!(" color={}", hex(c));
        }
        if let Some(t) = e.text_style {
            l += &format!(" text={}/{}/{}", t.size, t.line_height, t.weight);
        }
        if e.key.as_deref() == Some("column") {
            l += &format!(" width={}", e.rect[2]);
        }
        out.push(l);
    }
    out.join("\n")
}

fn in_mode(doc: Document, mode: Mode, size: u32) -> Win {
    let mut w = open(MemoryHost::new(doc, Policy::standalone()), None, SIZE);
    w.rt.update(move |s, _| {
        s.options.look = LookChoice {
            mode: Some(mode),
            size: Some(size),
            ..LookChoice::default()
        }
    });
    w.settle();
    w
}

/// folio's sample as it opens: a waiting decision, open threads, a suggestion.
fn opened(mode: Mode, size: u32) -> Win {
    in_mode(sample::document(), mode, size)
}

/// Sections, and decisions the agent took.
fn sections(mode: Mode, size: u32) -> Win {
    in_mode(sample::cm_draft(), mode, size)
}

/// The person chose, accepted, closed a thread, edits one block and asks on another.
fn at_work(mode: Mode, size: u32) -> Win {
    let mut w = opened(mode, size);
    w.press("opt-r1-1");
    w.press("accept-s0001");
    w.press("close_thread-t0001");
    w.host.set_conflict(Some("plan.conflict.md".into()));
    w.rt.update(|s, tx| {
        assert!(s.open_editor("goal", Writes::Text, tx));
        s.ask_block("store", tx);
    });
    w.settle();
    w.settle();
    assert!(w.has("edit-field") && w.has("ask-field"));
    w
}

/// An own answer, everything looked at, and the document done.
fn finished(mode: Mode, size: u32) -> Win {
    let mut w = opened(mode, size);
    let own = Kind::Own {
        block: "r1".into(),
        text: "leaf".into(),
        base: None,
    };
    w.host.apply(Op::person(own)).unwrap();
    w.settle();
    w.press("seen-all");
    w.cmd(Key::Command('d'));
    assert!(w.host.document().done());
    w
}

type Scene = fn(Mode, u32) -> Win;

#[rstest::rstest]
#[case::opened("opened", opened)]
#[case::sections("sections", sections)]
#[case::at_work("at_work", at_work)]
#[case::finished("finished", finished)]
fn with_no_look_from_the_host_the_page_draws_as_it_did(
    #[case] name: &str,
    #[case] scene: Scene,
    #[values(Mode::Light, Mode::Dark)] mode: Mode,
) {
    let w = scene(mode, 13);
    let mode = if mode == Mode::Dark { "dark" } else { "light" };
    insta::assert_snapshot!(format!("{name}_{mode}"), drawn(&w));
}

/// The snapshots say a border's colour, not its width.
#[rstest::rstest]
fn the_edges_of_a_new_block_and_of_a_thread_are_as_wide_as_they_were(#[values(Mode::Light, Mode::Dark)] mode: Mode) {
    let mut w = opened(mode, 13);
    for key in ["block-goal", "thread-t0001", "thread-t0003"] {
        assert_eq!(w.left_border(key), 3, "{key}");
    }
}
