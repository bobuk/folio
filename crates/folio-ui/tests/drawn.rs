//! How the page draws, and where the strip at the bottom has its parts. The page: each element's fill, border, radius, padding, gap and text style. The
//! snapshots were taken before a host could change the page's look, so they hold folio's own
//! window to the values it had. No size that depends on measured text is in them.

mod common;
#[path = "tasks/desk.rs"]
#[allow(dead_code)]
mod desk;

use common::*;
use folio_core::{Document, Kind, MessageId, MessageKind, Op, Policy};
use folio_ui::sample::{self, design};
use folio_ui::{Calling, Host, Look, LookChoice, MemoryHost, Mode, Offer, Terms, Writes};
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

/// An agent whose reader polls, with every question unanswered for minutes; a person can call it.
fn silent(host: &MemoryHost) {
    let asked = host.document().threads;
    host.set_agent(|a| {
        a.last_seen = Some(clock());
        a.since = Some(clock() - 600);
        a.asked = asked
            .iter()
            .map(|t| (MessageId::new(t.id.clone(), 1), clock() - 300))
            .collect();
    });
    let terms = Terms {
        agent: "Claude Code".into(),
        program: "/opt/agent".into(),
        real: None,
        directory: "/work".into(),
        actions: vec![],
        mark: "m".into(),
    };
    host.set_calling(Some(Calling {
        offer: Offer::Ready {
            terms,
            agreed: false,
            conversation: true,
        },
        run: None,
        failure: None,
    }));
}

/// What the strip has in each state of a document, at the ends of what a window may be.
#[rstest::rstest]
#[case::held("held", design::held(), &["agent-words", "instructions-left", "remaining", "nav-next", "done"], &["done-tasks", "call-agent"])]
#[case::silent("silent", design::held(), &["agent-words", "call-agent", "copy-request", "remaining", "nav-next", "done"], &["done-tasks"])]
#[case::ready("ready", design::ready(), &["agent-words", "done-tasks", "done"], &["remaining", "nav-next", "instructions-left"])]
#[case::empty("empty", Document::default(), &["agent-words", "footer-empty", "done"], &["remaining", "nav-next", "done-tasks"])]
#[case::finished("finished", design::ready(), &["done-line", "tasks-open", "reopen"], &["done", "remaining", "nav-next", "done-tasks"])]
fn the_strip_has_its_parts_in_the_window_and_apart(
    #[case] case: &str,
    #[case] doc: Document,
    #[case] has: &[&str],
    #[case] none: &[&str],
    #[values(640.0, 900.0, 1280.0)] width: f32,
    #[values(Mode::Light, Mode::Dark)] mode: Mode,
) {
    let size = (width, 700.0);
    let host = MemoryHost::new(doc, Policy::cm())
        .with_navigation()
        .with_instructions()
        .with_document_path("/work/plan.md");
    let desk = desk::FakeDesk::over(&host);
    let host = host.with_tasks(desk);
    match case {
        "silent" => silent(&host),
        "held" => {
            let ask = Kind::Ask {
                thread: None,
                block: "goal".into(),
                range: None,
                text: "Add a shelf for children.".into(),
                kind: MessageKind::Instruction,
            };
            host.apply(Op::person(ask)).map(drop).unwrap();
        }
        "finished" => drop(host.apply(Op::person(Kind::Done { at: 1 })).unwrap()),
        _ => {}
    }
    let mut w = open(host, None, size);
    let mut look = |points| {
        w.rt.update(move |s, _| {
            s.options.look = LookChoice {
                mode: Some(mode),
                size: Some(points),
                ..LookChoice::default()
            }
        });
        w.settle();
        for key in has {
            inside(&w, key, size);
        }
        for key in none {
            assert!(!w.has(key), "`{key}` is there");
        }
        // Nothing covers another part, and nothing covers the page.
        let boxes: Vec<_> = has.iter().map(|k| (*k, w.rect(k))).collect();
        for (i, (a, p)) in boxes.iter().enumerate() {
            for (b, q) in &boxes[i + 1..] {
                let apart = p[0] + p[2] <= q[0] + 0.5
                    || q[0] + q[2] <= p[0] + 0.5
                    || p[1] + p[3] <= q[1] + 0.5
                    || q[1] + q[3] <= p[1] + 0.5;
                assert!(apart, "{points}: `{a}` {p:?} covers `{b}` {q:?}");
            }
        }
        let page = w.rect("page");
        let strip = w.rect("footer");
        assert!(page[1] + page[3] <= strip[1] + 0.5 && strip[1] + strip[3] <= size.1 + 0.5);
        (strip[3], w.rect(has[0]), w.rect(has[has.len() - 1]))
    };
    let (height, left, right) = look(13);
    // The buttons are at the right end. One row is 46 pt high; what the agent does stands in a row
    // above the buttons when both do not fit in one.
    assert!(right[0] + right[2] > width - 40.0, "{right:?}");
    let two = match case {
        "held" => width == 640.0,
        "silent" => width < 1280.0,
        _ => false,
    };
    if two {
        assert!(left[1] + left[3] <= right[1] && height < 80.0, "{height}");
    } else {
        assert!((height - 46.0).abs() <= 1.0, "{height}");
    }
    look(20);
}

/// Done has its colour only when nothing holds it.
#[rstest::rstest]
fn done_is_coloured_when_the_document_is_ready(#[values(Mode::Light, Mode::Dark)] mode: Mode) {
    let fill = |doc| {
        let w = in_mode(doc, mode, 13);
        let done = w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("done"));
        done.unwrap().fill
    };
    let accent = Look::new(folio_ui::ThemeId::Cm, mode == Mode::Dark, 13, folio_ui::Lang::Ru).accent;
    assert_eq!(fill(design::ready()), accent);
    assert_ne!(fill(design::waiting()), accent);
}
