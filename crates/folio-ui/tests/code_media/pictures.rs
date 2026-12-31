//! Diagrams and images: their places, their pictures, and why there is none.

use folio_core::{Content, Kind, Op};
use folio_ui::{Host, LookChoice, Mode, Motion, Reason};
use rstest::rstest;
use rune::{Key, Mods};

use super::*;

#[rstest]
#[case(FLOW, "Read → Keep")]
#[case("```mermaid\nsequenceDiagram\n  A->>B: hello\n```", "A → B: hello")]
#[case(
    "```mermaid\nstateDiagram-v2\n  [*] --> One\n  One --> Two: go\n```",
    "One → Two: go"
)]
fn a_diagram_has_its_place_then_its_picture_and_its_source_can_be_copied(#[case] src: &str, #[case] says: &str) {
    let mut m = text(src);
    m.rest();
    assert!(m.w.has("media-md-goal-c0-waits"));
    m.all();
    assert!(!m.w.has("media-md-goal-c0-waits"));
    let label = m.label("media-md-goal-c0-open");
    assert!(label.contains(says), "{label}");
    let code = src.trim_start_matches("```mermaid\n").trim_end_matches("\n```");
    assert_eq!(m.copy("media-md-goal-c0-copy"), code);
}

#[test]
fn a_diagram_takes_the_colours_of_the_theme() {
    let mut m = text(FLOW);
    let mut look = |mode| {
        m.w.rt.update(move |s, _| {
            s.options.look = LookChoice {
                mode: Some(mode),
                ..LookChoice::default()
            }
        });
        m.all();
        m.pixels("media-md-goal-c0-open")
    };
    let (light, dark) = (look(Mode::Light), look(Mode::Dark));
    // Of the boxes and the letters: the ground is clear.
    let mean = |p: &[u8]| {
        let solid: Vec<u64> = p.chunks(4).filter(|c| c[3] == 255).map(|c| u64::from(c[0])).collect();
        solid.iter().sum::<u64>() / solid.len() as u64
    };
    assert!(mean(&light) > mean(&dark) + 80, "{} and {}", mean(&light), mean(&dark));
}

#[rstest]
#[case("gantt\n  title A", Reason::DiagramKind)]
#[case("flowchart TD\n  A[Read --> B", Reason::DiagramWrong)]
#[case("flowchart TD\n  A[读取] --> B", Reason::DiagramLetters)]
fn a_diagram_that_is_not_drawn_shows_its_source_and_why(#[case] code: &str, #[case] why: Reason) {
    let mut m = text(&format!("```mermaid\n{code}\n```"));
    m.all();
    let says = m.w.says("media-md-goal-c0");
    assert!(says.contains(text_of(why.key())) && says.contains(code), "{says}");
    assert_eq!(m.copy("media-md-goal-c0-copy"), code);
}

#[test]
fn a_diagram_over_the_limits_shows_its_source() {
    let code = format!(
        "flowchart TD\n{}",
        "  a --> b\n".repeat(folio_ui::limits::DIAGRAM_ARROWS + 1)
    );
    let mut m = text(&format!("```mermaid\n{code}```"));
    m.all();
    assert_eq!(m.w.says("media-md-goal-c0-why"), text_of("diagram_large"));
}

#[test]
fn an_image_has_its_shape_and_is_no_wider_than_the_text() {
    let mut m = text(PICTURE);
    m.rest();
    assert!(m.w.has("media-md-goal-p0-waits"));
    m.all();
    let [_, _, w, h] = m.w.rect("media-md-goal-p0-open");
    assert_eq!((w, h), (300.0, 150.0), "its own size");
    assert!(m.label("media-md-goal-p0-open").contains("A red box"));
    let f = files();
    f.put("wide.png", png(3000, 600, [0, 90, 200]), 1);
    let mut m = MediaWin::over(document(vec![text_block("goal", "![w](wide.png)")]), SIZE, f);
    m.all();
    let ([x, _, w, h], [cx, _, cw, _]) = (m.w.rect("media-md-goal-p0-open"), m.w.rect("column"));
    assert!(x >= cx && x + w <= cx + cw + 0.5);
    assert!((w / h - 5.0).abs() < 0.05, "{w} x {h}");
}

#[rstest]
#[case("https://example.com/a.png", Reason::ImageNetwork)]
#[case("//example.com/a.png", Reason::ImageNetwork)]
#[case("file:///a.png", Reason::ImageScheme)]
#[case("gone.png", Reason::ImageMissing)]
#[case("broken.png", Reason::ImageBroken)]
#[case("words.png", Reason::ImageKind)]
fn an_image_that_is_not_shown_says_why_and_stays_a_link(#[case] address: &str, #[case] why: Reason) {
    let f = files();
    f.put("broken.png", png(40, 40, [1, 2, 3])[..50].to_vec(), 1);
    f.put("words.png", b"only words".to_vec(), 1);
    let doc = document(vec![text_block(
        "goal",
        &format!("![A plan]({address})\n\n![]({address})"),
    )]);
    let mut m = MediaWin::over(doc, SIZE, f);
    m.all();
    assert_eq!(m.w.says("media-md-goal-p0-why"), text_of(why.key()));
    assert_eq!(m.w.says("media-md-goal-p0-link"), "A plan");
    assert_eq!(
        m.w.says("media-md-goal-p1-link"),
        address,
        "with no description, its address"
    );
    let local = !matches!(why, Reason::ImageNetwork | Reason::ImageScheme);
    assert_eq!(
        m.files.reads().is_empty(),
        !local,
        "nothing is asked of its host for an address"
    );
}

#[test]
fn a_picture_opens_over_the_window_grows_and_closes_where_the_person_was() {
    let mut blocks: Vec<_> = (0..30)
        .map(|i| text_block(&format!("b{i}"), "Words of a part."))
        .collect();
    blocks[15] = text_block("goal", PICTURE);
    let mut m = MediaWin::over(document(blocks), (900.0, 500.0), files());
    for _ in 0..40 {
        let ([_, y, _, h], [_, py, _, ph]) = (m.w.rect("media-md-goal-p0"), m.w.rect("page"));
        if y > py && y + h < py + ph {
            break;
        }
        m.wheel(-60.0);
        m.rest();
    }
    m.all();
    let at = m.offset();
    assert!(at > 0.0);
    // Esc closes it.
    m.press("media-md-goal-p0-open");
    m.all();
    assert!(m.w.has("media-zoom"));
    let small = m.w.rect("media-zoom");
    assert!((small[2] / small[3] - 2.0).abs() < 0.02, "its shape: {small:?}");
    m.press("image-preview-zoom-in");
    m.frames(60);
    let large = m.w.rect("media-zoom");
    assert!(large[2] > small[2] * 1.1, "{small:?} then {large:?}");
    let esc = |m: &mut MediaWin| {
        m.w.rt.key(rune::KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        m.frames(60);
    };
    esc(&mut m);
    assert!(m.w.has("media-zoom"), "the first Esc takes the size back");
    esc(&mut m);
    assert!(!m.w.has("media-zoom"));
    assert_eq!(m.offset(), at);
    // «Закрыть» closes it too.
    m.press("media-md-goal-p0-open");
    m.press("image-preview-close");
    m.frames(60);
    assert!(!m.w.has("media-zoom"));
    assert_eq!(m.offset(), at);

    // It moves as the window does: by the wish of the host under the system's, also while open.
    m.press("media-md-goal-p0-open");
    m.all();
    // How wide it is after each frame of a press on «+».
    let zoomed = |m: &mut MediaWin| {
        m.w.tap("image-preview-zoom-in");
        let mut wide = |n| {
            m.frames(n);
            m.w.rect("media-zoom")[2]
        };
        (wide(2), wide(60))
    };
    let (soon, end) = zoomed(&mut m);
    assert!(soon < end - 1.0, "it grows: {soon} to {end}");
    m.w.rt.set_system_reduced_motion(true);
    m.frames(2);
    let (soon, end) = zoomed(&mut m);
    assert_eq!(soon, end, "the system wants no motion");
    esc(&mut m);
    m.w.rt.set_system_reduced_motion(false);
    m.w.host.set_motion(Motion::Still);
    m.frames(2);
    let (soon, end) = zoomed(&mut m);
    assert_eq!(soon, end, "the host wants no motion");
    // The hand moves a picture larger than the window all the same.
    for _ in 0..8 {
        m.w.tap("image-preview-zoom-in");
        m.frames(1);
    }
    let before = m.w.rect("media-zoom");
    m.w.rt.pointer_move(450.0, 250.0);
    m.w.rt.pointer_down(450.0, 250.0);
    m.w.rt.pointer_move(420.0, 230.0);
    m.frames(1);
    let now = m.w.rect("media-zoom");
    assert_eq!((now[0], now[1]), (before[0] - 30.0, before[1] - 20.0), "at once");
    m.w.rt.pointer_up(420.0, 230.0);
}

#[test]
fn a_narrower_window_gets_a_picture_of_its_width_and_keeps_the_old_one_until_then() {
    let f = files();
    f.put("wide.png", png(3000, 600, [0, 90, 200]), 1);
    let mut m = MediaWin::over(document(vec![text_block("goal", "![w](wide.png)")]), SIZE, f);
    m.all();
    let started = m.held.started();
    m.w.rt.set_viewport((620.0, 800.0), 1.0);
    m.rest();
    let ([x, _, w, h], [cx, _, cw, _]) = (m.w.rect("media-md-goal-p0-open"), m.w.rect("column"));
    assert!(x + w <= cx + cw + 0.5 && (w / h - 5.0).abs() < 0.05);
    assert!(m.held.started() > started, "it is made again for the width");
    m.all();
    assert!(m.w.has("media-md-goal-p0-open"));
}

#[test]
fn a_picture_in_an_option_opens_and_chooses_nothing() {
    let mut m = decision("Which?", [FLOW, PICTURE], "");
    m.all();
    for key in ["media-part-option_text-0-store-c0", "media-part-option_text-1-store-p0"] {
        m.press(&format!("{key}-open"));
        assert!(m.w.has("media-zoom"));
        m.press("image-preview-close");
        m.frames(60);
    }
    assert_eq!(m.w.host.applied(), []);
}

const RED: &str = "images/red.png";
const OPEN: &str = "media-md-goal-p0-open";

/// The bytes of a picture that ends too early.
fn damaged() -> Vec<u8> {
    png(40, 40, [1, 2, 3])[..50].to_vec()
}

/// The agent writes the block again, with no picture: only the window over it shows one.
fn without_the_block(m: &mut MediaWin) {
    let d = m.w.host.document();
    let op = Kind::Revise {
        block: "goal".into(),
        base: d.block("goal").unwrap().content_version(),
        content: Content::Text {
            text: "Only words.".into(),
        },
        depends_on: None,
        heading: None,
    };
    m.w.host.apply(Op::agent(op)).unwrap();
    m.all();
    assert!(!m.w.has(OPEN) && m.w.has("media-zoom"));
}

/// So long that the files are looked at again; the jobs of that wait.
fn next_look(m: &mut MediaWin) {
    m.frames(140);
    assert!(m.held.len() > 0, "nobody looked at the file");
}

#[rstest]
#[case::it_is_gone(None)]
#[case::it_is_damaged(Some(damaged()))]
fn an_open_picture_whose_block_left_closes_when_its_file_is_lost(#[case] file: Option<Vec<u8>>) {
    let mut m = text(PICTURE);
    m.all();
    m.press(OPEN);
    m.all();
    m.press("image-preview-zoom-in");
    without_the_block(&mut m);
    match file {
        Some(bytes) => m.files.put(RED, bytes, 2),
        None => m.files.files.lock().unwrap().clear(),
    }
    next_look(&mut m);
    assert!(m.w.has("media-zoom"), "nobody knows yet");
    m.all();
    assert!(!m.w.has("media-zoom"));
    // For good, also when the file is back.
    m.files.put(RED, png(300, 150, [200, 30, 30]), 3);
    m.frames(140);
    m.all();
    assert!(!m.w.has("media-zoom"));
}

#[test]
fn the_picture_of_the_page_shows_until_the_large_one_is_made() {
    let mut m = text(PICTURE);
    m.all();
    m.press(OPEN);
    assert!(m.held.len() > 0, "the large one is not made yet");
    assert!(m.w.has("media-zoom"));
}

#[test]
fn an_error_of_the_same_file_keeps_the_picture_of_the_page_and_one_of_another_file_closes_it() {
    let mut m = text(PICTURE);
    m.all();
    // The stamp is the one the picture of the page has.
    m.files.put(RED, damaged(), 1);
    m.press(OPEN);
    m.all();
    assert!(m.w.has("media-zoom"));
    without_the_block(&mut m);
    // The same words of the error, of another file.
    m.files.put(RED, damaged(), 2);
    next_look(&mut m);
    m.all();
    assert!(!m.w.has("media-zoom"));
}

#[test]
fn a_file_that_came_back_keeps_the_picture_open_until_the_next_error() {
    let mut m = text(PICTURE);
    m.all();
    m.press(OPEN);
    m.all();
    // The large one is asked for first. It waits while the page looks at the file once more.
    next_look(&mut m);
    assert_eq!(m.held.len(), 2);
    m.held.go(1);
    next_look(&mut m);
    assert_eq!(m.held.len(), 2);
    let file = m.files.files.lock().unwrap().remove(RED).unwrap();
    m.held.go(0);
    m.files.put(RED, file.bytes, 2);
    m.held.go(0);
    m.rest();
    assert!(m.w.has("media-zoom"), "the picture of the page is newer than the error");
    // The next look at the file for the window ends as the one before: nothing new to show.
    assert_eq!(m.held.len(), 1);
    m.files.files.lock().unwrap().clear();
    m.held.go(0);
    m.rest();
    assert!(!m.w.has("media-zoom"));
}
