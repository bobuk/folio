//! A large document with code, diagrams and images for the example `folio_code_media` and the
//! tests of what a document draws: [`BLOCKS`] blocks, of them [`CODE`] with code, [`DIAGRAMS`]
//! with a Mermaid diagram and [`IMAGES`] with an image. It is the same at each call.

use folio_core::{Attrs, Author, Block, Content, Decision, DecisionOption, Document, WaitReason};
use rune::encode_png_rgba8;

pub const BLOCKS: usize = 1000;
pub const CODE: usize = 100;
pub const DIAGRAMS: usize = 50;
pub const IMAGES: usize = 50;
/// The images of the document are of this many files.
pub const FILES: usize = 25;

/// What block `i` of the large document shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    Words,
    Code(usize),
    Diagram(usize),
    Image(usize),
}

/// Every tenth block is code, every twentieth a diagram, every twentieth an image.
pub fn shows(i: usize) -> Shows {
    match i % 20 {
        3 => Shows::Code(i / 10),
        13 => Shows::Code(i / 10),
        7 => Shows::Diagram(i / 20),
        17 => Shows::Image(i / 20),
        _ => Shows::Words,
    }
}

/// The large document. In every hundred blocks one with code, one with a diagram and one with an
/// image are decisions, so the parts of a decision are there too; the first three wait for the
/// person.
pub fn document() -> Document {
    let mut d = Document::default();
    d.meta.title = Some("Code, diagrams and images".into());
    d.blocks = (0..BLOCKS).map(block).collect();
    d
}

fn block(i: usize) -> Block {
    let words = words(i);
    let content = if matches!(i % 100, 53 | 67 | 77) {
        decision(words, i < 100)
    } else {
        Content::Text { text: words }
    };
    Block {
        id: format!("b{i}"),
        section: None,
        heading: i.is_multiple_of(5).then(|| format!("Part {}", i / 5 + 1)),
        attrs: Attrs::default(),
        author: Author::Agent,
        depends_on: vec![],
        rewrite: false,
        seen: true,
        content,
    }
}

fn words(i: usize) -> String {
    match shows(i) {
        Shows::Words => format!(
            "Paragraph {i} says **what** the part does, names `value_{i}` and goes on for a line or two, \
             so that the page has the height of a real one.\n\nIt ends with a second paragraph."
        ),
        Shows::Code(n) => {
            let (lang, code) = code(n);
            format!("The code of step {n}:\n\n```{lang}\n{code}\n```")
        }
        Shows::Diagram(n) => format!("```mermaid\n{}\n```", diagram(n)),
        Shows::Image(n) => format!("![Picture {n}]({})", image_name(n % FILES)),
    }
}

fn decision(question: String, open: bool) -> Content {
    let option = |label: &str, text: &str| DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    };
    Content::Decision(Decision {
        question,
        options: vec![option("a", "Keep it as it is"), option("b", "Change `value`")],
        chosen: (!open).then_some(0),
        own: None,
        recommended: Some(0),
        reason: "It is less work.".into(),
        decided_by: Author::Agent,
        confirmed_at: None,
        waits: open.then_some(WaitReason::Scope),
        product: false,
    })
}

/// A few lines in each language with a highlighter, by its tag.
pub const LANGUAGES: [(&str, &str); 10] = [
    (
        "rust",
        "/// Step {n}.\npub fn step_{n}(items: &[u32]) -> Option<u32> {\n    let found = items.iter().find(|x| **x > {n})?;\n    Some(found * 2) // twice\n}",
    ),
    (
        "python",
        "def step_{n}(items: list[int]) -> int:\n    \"\"\"Step {n}.\"\"\"\n    for x in items:\n        if x > {n}:\n            return x * 2  # twice\n    return 0",
    ),
    (
        "javascript",
        "export function step{n}(items) {\n  const found = items.find((x) => x > {n});\n  return found ? `${found * 2}` : null; // twice\n}",
    ),
    (
        "typescript",
        "export function step{n}(items: number[]): number | null {\n  const found = items.find((x) => x > {n});\n  return found ? found * 2 : null; // twice\n}",
    ),
    (
        "go",
        "// Step{n} doubles the first large item.\nfunc Step{n}(items []int) (int, error) {\n\tfor _, x := range items {\n\t\tif x > {n} {\n\t\t\treturn x * 2, nil\n\t\t}\n\t}\n\treturn 0, errors.New(\"none\")\n}",
    ),
    (
        "json",
        "{\n  \"step\": {n},\n  \"name\": \"twice\",\n  \"on\": true,\n  \"items\": [1, 2.5, null]\n}",
    ),
    (
        "yaml",
        "# Step {n}\nstep: {n}\nname: \"twice\"\non: true\nitems:\n  - 1\n  - two",
    ),
    (
        "toml",
        "# Step {n}\n[step]\nnumber = {n}\nname = \"twice\"\non = true\nitems = [1, 2]",
    ),
    (
        "sql",
        "-- Step {n}\nSELECT name, count(*) AS n\nFROM items\nWHERE size > {n} AND name <> 'none'\nGROUP BY name;",
    ),
    (
        "sh",
        "#!/bin/sh\n# Step {n}\nfor f in *.txt; do\n  if [ -s \"$f\" ]; then\n    echo \"$f\" | wc -c\n  fi\ndone",
    ),
];

/// The language and the code of code block `n`; every tenth one is long.
pub fn code(n: usize) -> (&'static str, String) {
    let (lang, words) = LANGUAGES[n % LANGUAGES.len()];
    let times = if (n / 10 + n).is_multiple_of(10) { 60 } else { 2 };
    let part = |i: usize| words.replace("{n}", &(n * 100 + i).to_string());
    (lang, (0..times).map(part).collect::<Vec<_>>().join("\n\n"))
}

/// The Mermaid source of diagram `n`: a flowchart, a sequence or a state diagram.
pub fn diagram(n: usize) -> String {
    match n % 3 {
        0 => format!(
            "flowchart TD\n  A[Read {n}] --> B{{Is it new?}}\n  B -->|yes| C[Keep it]\n  B -->|no| D[Skip it]\n  C --> E((Done))\n  D --> E"
        ),
        1 => format!(
            "sequenceDiagram\n  participant P as Person\n  participant A as Agent\n  P->>A: Question {n}\n  A->>A: Look it up\n  A-->>P: Answer {n}"
        ),
        _ => format!(
            "stateDiagram-v2\n  [*] --> Open\n  Open --> Answered: answer {n}\n  Answered --> Open: reply\n  Answered --> [*]"
        ),
    }
}

/// The address of image file `n` in the document.
pub fn image_name(n: usize) -> String {
    format!("images/picture-{n}.png")
}

/// The bytes of image file `n`: a PNG with bands of colour and a square.
pub fn image(n: usize) -> Vec<u8> {
    let (w, h) = (640 + 40 * (n as u32 % 8), 400 + 30 * (n as u32 % 5));
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let inside = x > w / 4 && x < w / 2 && y > h / 4 && y < h * 3 / 4;
            let band = ((x * 6 / w + y * 4 / h + n as u32) % 6) as u8;
            let base = if inside { 230 } else { 60 + band * 24 };
            rgba.extend_from_slice(&[base, 120 + band * 10, 200 - band * 20, 255]);
        }
    }
    encode_png_rgba8(w, h, &rgba).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_large_document_has_the_blocks_it_names() {
        let of = |f: fn(Shows) -> bool| (0..BLOCKS).filter(|&i| f(shows(i))).count();
        assert_eq!(document().blocks.len(), BLOCKS);
        assert_eq!(of(|s| matches!(s, Shows::Code(_))), CODE);
        assert_eq!(of(|s| matches!(s, Shows::Diagram(_))), DIAGRAMS);
        assert_eq!(of(|s| matches!(s, Shows::Image(_))), IMAGES);
        assert!((0..FILES).all(|n| image(n).starts_with(b"\x89PNG")));
    }
}
