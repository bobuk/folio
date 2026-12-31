//! What moves while the agent works (SPEC §7): a pen at its line, at the question and at the block,
//! and a light along that block. Nothing else that the window knows of the agent moves.

use folio_ui::Motion;

use super::*;

/// The three places, each with a pen.
const LINE_PEN: &str = "agent-pen";
const ASKED: &str = "pen-t0001";
const BLOCK: &str = "pen-steps";

/// The plan with one question, whose message is the first of its thread.
fn asked() -> Document {
    let ask = Kind::Ask {
        thread: None,
        block: "risks".into(),
        range: None,
        text: "Why none?".into(),
        kind: MessageKind::Question,
    };
    step_by(&plan(), Op::person(ask))
}

fn question() -> MessageId {
    MessageId::new(tid(1), 1)
}

/// The agent answers the question and rewrites `steps`, with this note, since `at`.
fn works(h: &MemoryHost, note: &str, at: i64) {
    h.set_agent(|a| {
        *a = reader(T, at);
        let note = note.to_owned();
        a.working.insert(question(), Working { note, at });
        a.active = Some(at);
        let p = PickWork {
            acked: Some(at),
            work: work(&["steps"], "", at),
            needs: vec!["steps".into()],
            ..chosen_at(T)
        };
        a.picks.insert("store".into(), p);
    });
}

fn short(w: &mut Win, frames: usize) {
    (0..frames).for_each(|_| {
        w.rt.frame(1.0 / 60.0);
    });
}

fn at(w: &Win, key: &str) -> [f32; 4] {
    let els = w.rt.elements();
    let found = els.into_iter().find(|e| e.key.as_deref() == Some(key));
    found.unwrap_or_else(|| panic!("no element `{key}`")).rect
}

/// The nib of a pen goes along its line.
fn moves(w: &mut Win, pen: &str) -> bool {
    let nib = format!("{pen}-nib");
    let before = at(w, &nib);
    short(w, 4);
    at(w, &nib) != before
}

/// The window wants a frame before the tick of the statuses, which comes once a second or less.
fn wants_frames(w: &Win) -> bool {
    w.rt.next_wake().is_some_and(|d| d.as_secs_f64() < 0.1)
}

fn pens(w: &Win) -> Vec<String> {
    let keys = w.rt.elements().into_iter().filter_map(|e| e.key);
    let mut all: Vec<_> = keys
        .filter(|k| [LINE_PEN, ASKED, BLOCK].contains(&k.as_str()))
        .collect();
    all.sort();
    all
}

#[test]
fn a_pen_writes_at_the_line_the_question_and_the_block_and_only_while_the_work_is_fresh() {
    let mut w = open(asked(), Lang::En, Some(PATH));
    let quiet = |w: &Win, why: &str| {
        assert!(pens(w).is_empty() && !wants_frames(w), "{why}: {:?}", pens(w));
        assert!(w.rt.find("stripe-steps").is_none(), "{why}");
    };
    quiet(&w, "a question waits");
    w.host.set_agent(|a| {
        *a = reader(T, T);
        a.picks.insert(
            "store".into(),
            PickWork {
                acked: Some(T),
                needs: vec!["steps".into()],
                ..chosen_at(T)
            },
        );
    });
    w.at(T + 1);
    quiet(&w, "a program listens and the agent has seen the choice");

    works(&w.host, "reads the plan", T + 1);
    w.at(T + 2);
    assert_eq!(pens(&w), [LINE_PEN, BLOCK, ASKED]);
    for pen in [LINE_PEN, BLOCK, ASKED] {
        assert!(moves(&mut w, pen), "{pen} stands");
    }
    assert!(at(&w, "pen-t0001-ink")[1] > at(&w, "thread-t0001")[1]);
    let light = at(&w, "stripe-steps-light");
    short(&mut w, 10);
    assert_ne!(at(&w, "stripe-steps-light"), light, "the light goes along the block");
    let pale = |w: &Win| w.rt.presented("body-steps").unwrap().1;
    assert!(pale(&w) < 0.6, "the old words are pale");
    assert!(w.words("live-t0001").unwrap().contains("reads the plan"));

    w.at(T + 1 + FRESH);
    quiet(&w, "nobody knows whether it still works");
    assert_eq!(pale(&w), 1.0);
}

#[test]
fn the_end_of_the_work_a_hidden_window_and_reduce_motion_stop_every_frame() {
    let mut w = open(asked(), Lang::En, Some(PATH));
    works(&w.host, "", T);
    w.at(T + 1);
    assert!(wants_frames(&w));

    // The system's wish is over the host's, and both may change while the window is open.
    let stands = |w: &mut Win, why: &str| {
        short(w, 3);
        assert!(!wants_frames(w) && !moves(w, LINE_PEN), "{why}");
        let (pen, nib) = (at(w, LINE_PEN), at(w, "agent-pen-nib"));
        assert!(nib[0] > pen[0] + 0.8 * pen[2], "{why}: the line is whole");
        assert_eq!(w.rt.presented("stripe-steps").unwrap().1, 1.0);
        let (light, edge) = (at(w, "stripe-steps-light"), at(w, "stripe-steps"));
        assert!(light[1] + light[3] < edge[1], "{why}: no light on the edge");
    };
    w.rt.set_system_reduced_motion(true);
    stands(&mut w, "the system");
    assert_eq!(w.rt.state.motion(), Motion::Still);
    w.rt.set_system_reduced_motion(false);
    short(&mut w, 2);
    assert!(moves(&mut w, LINE_PEN), "it goes on");
    w.host.set_motion(Motion::Still);
    stands(&mut w, "the host");
    w.host.set_motion(Motion::Soft);
    short(&mut w, 2);
    assert!(moves(&mut w, LINE_PEN));

    // What happens while nobody looks is not played afterwards.
    w.rt.set_live_visible(false);
    short(&mut w, 2);
    assert!(!wants_frames(&w), "nobody sees the window");
    w.host.set_agent(|a| *a = reader(T, T + 1));
    let mut d = w.host.document();
    let steps = d.blocks.iter_mut().find(|b| b.id == "steps").unwrap();
    steps.content = text("Make two tables, one of them for the notes.");
    w.host.set_document(d);
    short(&mut w, 2);
    w.rt.set_live_visible(true);
    short(&mut w, 2);
    assert!(pens(&w).is_empty() && !wants_frames(&w));
    assert_eq!(w.rt.presented("body-steps").unwrap().1, 1.0);

    works(&w.host, "", T + 1);
    short(&mut w, 30);
    assert_eq!(pens(&w).len(), 3);
    w.host.set_agent(|a| *a = reader(T, T + 1));
    w.at(T + 1);
    assert!(pens(&w).is_empty() && !wants_frames(&w), "the work is over");
}

#[test]
fn another_note_takes_the_place_of_the_old_one_in_150_ms() {
    let mut w = open(asked(), Lang::En, Some(PATH));
    works(&w.host, "reads the plan", T);
    w.at(T + 1);
    for key in ["agent-words", "live-t0001"] {
        assert_eq!(w.rt.presented(key).unwrap().1, 1.0, "{key}");
    }
    let place = at(&w, "live-t0001");
    works(&w.host, "looks at the risks", T + 1);
    short(&mut w, 2);
    let (rect, shown) = w.rt.presented("live-t0001").unwrap();
    assert!(w.words("live-t0001").unwrap().contains("looks at the risks"));
    assert!(shown > 0.0 && shown < 1.0 && rect[1] > place[1], "{shown} {rect:?}");
    short(&mut w, 10);
    assert_eq!(w.rt.presented("live-t0001").unwrap(), (at(&w, "live-t0001"), 1.0));
    assert_eq!(at(&w, "live-t0001")[1], place[1]);
    // The same note again is no news.
    works(&w.host, "looks at the risks", T + 1);
    short(&mut w, 2);
    assert_eq!(w.rt.presented("live-t0001").unwrap().1, 1.0);
}

/// The words at the head of `steps` about its rewrite.
fn label(w: &Win) -> Vec<String> {
    let els = w.rt.elements();
    let top = &els.iter().find(|e| e.key.as_deref() == Some("top-steps")).unwrap().path;
    let inside = els.iter().filter(|e| e.path.starts_with(&format!("{top}/")));
    let of = ["rewrite", "rewrite_waits"].map(|k| texts::t(Lang::En, k));
    inside
        .filter_map(|e| e.text.clone())
        .filter(|t| of.contains(&t.as_str()))
        .collect()
}

#[rstest]
#[case::a_file(Some(PATH))]
#[case::no_path(None)]
fn the_mark_of_a_rewrite_says_that_the_agent_writes_only_while_it_does(#[case] path: Option<&str>) {
    let mut w = open(step_by(&asked(), pick("store", 1)), Lang::En, path);
    let steps = |w: &Win| w.host.document().block("steps").unwrap().rewrite;
    assert!(steps(&w), "the choice marks what depends on it");
    assert_eq!(label(&w), ["waiting to be rewritten"]);
    assert!(pens(&w).is_empty() && !wants_frames(&w));
    works(&w.host, "", T);
    w.at(T + 1);
    assert_eq!(label(&w), ["the agent is writing"], "one label, not two");
    assert!(moves(&mut w, BLOCK));
    assert_eq!(
        pens(&w).contains(&LINE_PEN.to_owned()),
        path.is_some(),
        "this host has no line"
    );
    w.at(T + FRESH);
    assert_eq!(label(&w), ["waiting to be rewritten"]);
    assert!(pens(&w).is_empty() && !wants_frames(&w));
}
