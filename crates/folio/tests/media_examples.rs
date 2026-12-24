//! What docs/format.md says of code, diagrams and images is what folio does: its examples are drawn,
//! its limits are the ones of the program; and the large example has what it names.
#![cfg(feature = "window")]

mod common;
#[path = "../examples/folio_code_media.rs"]
#[allow(dead_code)]
mod example;

use common::window::Win;
use folio_ui::limits::*;
use folio_ui::sample::media;
use rstest::rstest;

const FORMAT: &str = include_str!("../../../docs/format.md");
const SPEC: &str = include_str!("../../../SPEC.md");

/// The section of docs/format.md.
fn section() -> &'static str {
    let start = FORMAT.find("## Code, diagrams and images\n").expect("no section");
    let end = FORMAT[start..].find("\n## Beside the file").unwrap();
    &FORMAT[start..start + end]
}

/// The words of a file without its line breaks.
fn flat(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_example_of_the_format_is_drawn_whole() {
    let source = section().split("````markdown\n").nth(1).unwrap();
    let source = source.split("````").next().unwrap();
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("images")).unwrap();
    let red = [200, 30, 30, 255].repeat(40 * 20);
    let png = rune::encode_png_rgba8(40, 20, &red).unwrap();
    std::fs::write(d.path().join("images/first screen.png"), png).unwrap();
    let file = d.path().join("plan.md");
    std::fs::write(&file, format!("---\nfolio: 1\n---\n\n{source}")).unwrap();
    let w = Win::of_file(&file, (900.0, 3000.0));
    assert!(w.has("media-md-sync-c0-copy"));
    for key in ["c1-open", "c2-open", "c3-open", "p0-open"] {
        assert!(w.has(&format!("media-md-sync-{key}")), "{key} is not drawn");
    }
}

#[rstest]
#[case("code with colours", CODE_BYTES as u64, 1024, "KiB in one block")]
#[case("source of a diagram", DIAGRAM_BYTES as u64, 1024, "KiB")]
#[case("boxes or participants of a diagram", DIAGRAM_BOXES as u64, 1, "")]
#[case("arrows and notes of a diagram", DIAGRAM_ARROWS as u64, 1, "")]
#[case("image file", IMAGE_BYTES, 1024 * 1024, "MiB")]
#[case("side of an image", u64::from(IMAGE_SIDE), 1, "pixels")]
#[case("pixels of an image", IMAGE_PIXELS, 1_000_000, "million")]
fn a_limit_of_the_format_is_the_one_of_the_program(
    #[case] name: &str,
    #[case] value: u64,
    #[case] of: u64,
    #[case] unit: &str,
) {
    assert_eq!(value % of, 0);
    let row = format!("| {name} | {} |", format!("{} {unit}", value / of).trim());
    assert!(section().contains(&row), "{row}");
}

#[test]
fn the_limits_of_the_work_are_the_ones_of_the_program() {
    let (jobs, kept) = (WORK, WORK.bytes >> 20);
    let words = flat(section());
    for said in [
        format!("up to {NEAR} points above or below"),
        format!(
            "At most {} are made at once and {} wait; {} results and {kept} MiB of them are kept",
            jobs.running, jobs.queued, jobs.kept
        ),
        format!(
            "at most {KEPT_SIDE} pixels a side and {} million pixels",
            KEPT_PIXELS / 1_000_000
        ),
    ] {
        assert!(words.contains(&said), "docs/format.md does not say: {said}");
    }
    let spec = flat(SPEC);
    let said = format!(
        "{} jobs at once, {} that wait, {} results, {kept} MiB",
        jobs.running, jobs.queued, jobs.kept
    );
    assert!(
        spec.contains(&said) && spec.contains(&format!("within {NEAR} pt")),
        "{said}"
    );
}

/// Each name of a language the format gives has a lexer, and shows in more than one colour.
#[test]
fn every_language_of_the_format_has_colours() {
    let list = section().split("by the word after the fence:").nth(1).unwrap();
    let list = list.split("Code in another").next().unwrap();
    let names: Vec<&str> = list.split('`').skip(1).step_by(2).collect();
    assert!(names.len() >= 20, "{names:?}");
    let code = "{\"a\": 12}\nselect = 1\nreturn \"x\"\n";
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("plan.md");
    let mut blocks = String::from("---\nfolio: 1\n---\n");
    for (i, name) in names.iter().chain(&["none", ""]).enumerate() {
        blocks += &format!("\n## B {{#b{i}}}\n\n```{name}\n{code}```\n");
    }
    std::fs::write(&file, blocks).unwrap();
    let mut w = Win::of_file(&file, (900.0, 6000.0));
    let els = w.rt.elements();
    let mut pictures = (0..names.len() + 2).map(|i| {
        let mine = |e: &&rune::ElementInfo| e.path.contains(&format!("/md-b{i}/"));
        let e = els
            .iter()
            .filter(mine)
            .find(|e| e.text.as_deref().is_some_and(|t| t.contains("select")));
        w.rt.capture_subtree_pixels(&e.unwrap().path).unwrap().rgba().to_vec()
    });
    let colored: Vec<_> = pictures.by_ref().take(names.len()).collect();
    let plain: Vec<_> = pictures.collect();
    assert_eq!(plain[0], plain[1], "an unknown language is as none");
    for (name, picture) in names.iter().zip(colored) {
        assert_ne!(picture, plain[0], "{name} is plain");
    }
}

#[test]
fn the_large_example_is_the_document_it_says() {
    let d = tempfile::tempdir().unwrap();
    let file = example::write(d.path()).unwrap();
    let words = std::fs::read_to_string(&file).unwrap();
    let doc = folio::host::read(&file).unwrap().doc;
    assert_eq!(doc.blocks.len(), 1000);
    let fences = |lang: &str| {
        words
            .lines()
            .filter(|l| l.trim().starts_with(&format!("```{lang}")))
            .count()
    };
    let diagrams = fences("mermaid");
    // Each fence has two ends.
    assert_eq!(
        (fences("") / 2 - diagrams, diagrams, words.matches("![").count()),
        (100, 50, 50)
    );
    assert_eq!((media::CODE, media::DIAGRAMS, media::IMAGES), (100, 50, 50));
    let files = std::fs::read_dir(d.path().join("images")).unwrap().count();
    assert_eq!(files, media::FILES);
    assert!(words.lines().all(|l| !l.contains("/home/") && !l.contains("/Users/")));
}
