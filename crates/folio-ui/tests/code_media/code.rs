//! Code: its colours, its box and Copy.

use std::collections::HashSet;

use folio_ui::{LookChoice, Mode, limits};
use rstest::rstest;

use super::*;

const RUST: &str = "```rust\n/// A note.\nfn read(n: u32) -> String { format!(\"{n}\") }\n```";

/// How many hues the letters have: plain code is of one ink.
fn hues(m: &mut MediaWin, key: &str) -> usize {
    let pixels = m.pixels(key);
    let hue = |p: &[u8]| {
        let [r, g, b] = [p[0], p[1], p[2]].map(i32::from);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        // Of a clear colour only, not the grey of an edge.
        (max - min > 70).then_some((r == max, g == max, b == max, r > b))
    };
    pixels.chunks(4).filter_map(hue).collect::<HashSet<_>>().len()
}

fn mode(m: &mut MediaWin, mode: Mode) {
    m.w.rt.update(move |s, _| {
        s.options.look = LookChoice {
            mode: Some(mode),
            ..LookChoice::default()
        }
    });
    m.frames(2);
}

#[test]
fn code_is_there_at_once_and_gets_its_colours_when_they_are_read() {
    let mut m = text(RUST);
    m.rest();
    assert!(m.w.says("media-md-goal-c0").contains("fn read(n: u32)"));
    let plain = hues(&mut m, "media-md-goal-c0");
    m.all();
    let coloured = hues(&mut m, "media-md-goal-c0");
    assert!(coloured >= plain + 2, "{plain} hues, then {coloured}");
}

#[test]
fn another_mode_changes_the_colours_at_once_and_reads_nothing_again() {
    let mut m = text(RUST);
    m.all();
    mode(&mut m, Mode::Light);
    let (light, read) = (m.pixels("media-md-goal-c0"), m.held.started());
    mode(&mut m, Mode::Dark);
    assert_ne!(m.pixels("media-md-goal-c0"), light);
    assert!(hues(&mut m, "media-md-goal-c0") >= 2);
    m.rest();
    assert_eq!(m.held.started(), read);
}

#[rstest]
#[case("```\nfn main() {}\n```")]
#[case("```brainfuck\n+++[>+<-]\n```")]
#[case("```text\nfn main() {}\n```")]
#[case("Words.\n\n    fn main() {}")]
fn code_in_no_known_language_is_plain_and_asks_for_no_work(#[case] src: &str) {
    let mut m = text(src);
    m.rest();
    assert_eq!(m.held.started(), 0);
    assert!(m.w.has("media-md-goal-c0-copy"));
}

#[test]
fn a_long_line_stays_in_its_box_which_scrolls() {
    let long = format!("```rust\nlet a = \"{}\";\n```", "word ".repeat(200));
    let mut m = text(&long);
    m.all();
    let [x, _, w, _] = m.w.rect("column");
    let [bx, by, bw, bh] = m.w.rect("media-md-goal-c0");
    assert!(bx >= x && bx + bw <= x + w + 0.5, "the box is wider than the text");
    assert!(bh < 120.0, "one line, not wrapped");
    let left = |m: &MediaWin| {
        let els = m.w.rt.elements();
        let code = |e: &&rune::ElementInfo| {
            e.path.contains("media-md-goal-c0") && e.text.as_deref().is_some_and(|t| t.starts_with("let a"))
        };
        let e = els.iter().find(code);
        (e.unwrap().rect, e.unwrap().text_size.unwrap()[0])
    };
    let before = left(&m);
    assert!(before.1 > bw * 2.0, "{before:?} in {bw}");
    m.w.rt.pointer_move(bx + 40.0, by + bh - 20.0);
    m.w.rt.wheel_xy(bx + 40.0, by + bh - 20.0, -300.0, 0.0);
    m.rest();
    assert!(left(&m).0[0] < before.0[0] - 100.0, "it does not scroll");
}

#[rstest]
#[case("```rust\n    let a = 1;\n\n\tlet b = 2;\n```", "    let a = 1;\n\n\tlet b = 2;")]
#[case("```python\nprint(\"Привет, 世界 🫖\")\n```", "print(\"Привет, 世界 🫖\")")]
#[case("```sql\r\nSELECT 1\r\n  FROM a\r\n```", "SELECT 1\r\n  FROM a")]
#[case("- one\n\n  ```sh\n  a\n    b\n  ```", "a\n  b")]
#[case("~~~~json\n```\n{}\n```\n~~~~", "```\n{}\n```")]
#[case("```\n\n```", "")]
fn copy_gives_the_code_as_written_without_its_fences(#[case] src: &str, #[case] code: &str) {
    let mut m = text(src);
    assert_eq!(m.copy("media-md-goal-c0-copy"), code);
    let copied = text_of("media_copied");
    assert_eq!(m.w.says("media-md-goal-c0-copy"), copied);
    m.frames(120);
    assert_eq!(
        m.w.says("media-md-goal-c0-copy"),
        text_of("copy_code"),
        "it says so for a moment"
    );
}

#[test]
fn a_copy_that_failed_does_not_say_it_is_copied() {
    let mut m = text(RUST);
    m.press("media-md-goal-c0-copy");
    let request = m.w.rt.take_copy_request().unwrap();
    m.w.rt
        .complete_copy(request.id().unwrap(), Err(rune::CopyError::Failed("no".into())));
    m.rest();
    assert_eq!(m.w.says("media-md-goal-c0-copy"), text_of("copy_code"));
}

#[test]
fn a_diff_has_its_own_copy() {
    let mut m = text("```rust\nfn a() {}\n```\n\n```diff\n-one\n+two\n```");
    assert_eq!(m.copy("media-md-goal-d0-copy"), "-one\n+two");
}

#[test]
fn every_part_of_a_decision_has_its_code_and_copying_it_chooses_nothing() {
    let code = |n: u32| format!("Words.\n\n```rust\nlet n = {n};\n```");
    let mut m = decision(&code(1), [&code(2), &code(3)], &code(4));
    m.all();
    for (key, n) in [
        ("question-x", 1),
        ("option_text-0", 2),
        ("option_text-1", 3),
        ("reason-x", 4),
    ] {
        let copied = m.copy(&format!("media-part-{key}-store-c0-copy"));
        assert_eq!(copied, format!("let n = {n};"));
    }
    m.frames(60);
    assert_eq!(m.w.host.applied(), []);
}

#[test]
fn code_over_the_limit_is_plain_and_can_be_copied() {
    let code = "let a = 1;\n".repeat(limits::CODE_BYTES / 11 + 2);
    let mut m = text(&format!("```rust\n{code}```"));
    m.all();
    assert!(hues(&mut m, "media-md-goal-c0-copy") <= 1);
    assert_eq!(m.copy("media-md-goal-c0-copy"), code.trim_end());
}
