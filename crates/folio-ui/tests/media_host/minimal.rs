//! A host with the three calls it must have. The snapshots were taken with the window as it was
//! before it knew of code, diagrams and images, so they hold it to that window.

use folio_core::{Attrs, Author, Block, Changes, Content, Decision, DecisionOption, Document, Error, Op, Policy};
use folio_ui::{Host, LookChoice, MemoryHost, Mode, Notify, Snapshot};

use crate::common::*;

/// Only what every host has.
struct Minimal(MemoryHost);

impl Host for Minimal {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.0.apply(op)
    }

    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }
}

/// Code in a known language and in none, a diagram, a broken one, images of every kind, and a
/// decision with them in its parts.
pub fn document() -> Document {
    let texts = [
        "Look:\n\n```rust\nfn main() {\n    let long = \"a line that is much longer than the column of the page, so it has to go somewhere\";\n}\n```",
        "```\nplain\n```\n\n    indented",
        "```mermaid\nflowchart TD\n  A[One] --> B[Two]\n```",
        "```mermaid\nno diagram\n```",
        "Words ![A picture](images/a.png) and ![](https://example.com/b.png).",
        "```diff\n-old\n+new\n```",
    ];
    let mut blocks: Vec<Block> = (texts.iter().enumerate())
        .map(|(i, t)| text_block(&format!("b{i}"), t))
        .collect();
    let option = |label: &str, text: &str| DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    };
    blocks.push(Block {
        id: "d".into(),
        section: None,
        heading: None,
        attrs: Attrs::default(),
        author: Author::Agent,
        depends_on: vec![],
        rewrite: false,
        seen: true,
        content: Content::Decision(Decision {
            question: "Which?\n\n```json\n{\"a\": 1}\n```".into(),
            options: vec![option("`a`", "```sh\nls\n```"), option("b", "![B](b.png)")],
            chosen: None,
            own: None,
            recommended: Some(0),
            reason: "```mermaid\nflowchart TD\n  A --> B\n```".into(),
            decided_by: Author::Agent,
            confirmed_at: None,
            waits: None,
            product: false,
        }),
    });
    Document {
        preamble: "Before all: `x`.\n\n```toml\na = 1\n```".into(),
        blocks,
        ..Document::default()
    }
}

fn opened(mode: Mode) -> Win {
    let host = MemoryHost::new(document(), Policy::standalone());
    let mut w = open_host(Minimal(host.clone()), host, (900.0, 2400.0));
    w.rt.update(move |s, _| {
        s.options.look = LookChoice {
            mode: Some(mode),
            ..LookChoice::default()
        }
    });
    w.settle();
    w
}

/// Where each element is in the tree, its words and its look.
fn drawn(w: &Win) -> String {
    let line = |e: rune::ElementInfo| {
        let look = [Some(e.fill), e.border_color, e.text_color].map(|c| c.map_or("-".into(), |c| c.hex()));
        let style = e
            .text_style
            .map(|t| format!("{}/{}/{}", t.size, t.line_height, t.weight));
        let words = e.text.map(|t| format!("{t:?}"));
        format!(
            "{} {} {} {}",
            e.path.trim_start_matches("kit-root/"),
            look.join(" "),
            style.unwrap_or_default(),
            words.unwrap_or_default()
        )
    };
    w.rt.elements().into_iter().map(line).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_host_that_says_nothing_has_the_window_as_it_was() {
    insta::assert_snapshot!("light", drawn(&opened(Mode::Light)));
    insta::assert_snapshot!("dark", drawn(&opened(Mode::Dark)));
}
/// Its code has one colour, whatever its language is.
#[test]
fn a_host_that_says_nothing_has_plain_code() {
    let code = |lang: &str| {
        let text = format!("```{lang}\nfn a() -> u8 {{ 1 }} // one\n```");
        let doc = Document {
            blocks: vec![text_block("b", &text)],
            ..Document::default()
        };
        let host = MemoryHost::new(doc, Policy::standalone());
        let mut w = open_host(Minimal(host.clone()), host, (900.0, 400.0));
        let pixels = w.rt.capture_subtree_pixels("md-b").unwrap();
        pixels.rgba().to_vec()
    };
    assert_eq!(code("rust"), code(""));
}
