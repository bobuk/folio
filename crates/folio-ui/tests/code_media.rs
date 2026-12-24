//! Code, diagrams and images in the window (SPEC §7), the same in a text block and in the parts of
//! a decision: what is drawn, what is copied, and what a question about them quotes.

#[path = "code_media/ask.rs"]
mod ask;
#[path = "code_media/cards.rs"]
mod cards;
#[path = "code_media/code.rs"]
mod code;
mod common;
#[path = "common/media.rs"]
mod held;
#[path = "code_media/pictures.rs"]
mod pictures;

use common::*;
use folio_core::{Author, Block, Content, Decision, DecisionOption, Document};
use held::{Files, MediaWin, png};

pub const FLOW: &str = "```mermaid\nflowchart TD\n  A[Read] --> B[Keep]\n```";
pub const PICTURE: &str = "![A red box](images/red.png)";

pub fn files() -> Files {
    let files = Files::default();
    files.put("images/red.png", png(300, 150, [200, 30, 30]), 1);
    files
}

pub fn document(blocks: Vec<Block>) -> Document {
    Document {
        blocks,
        ..Document::default()
    }
}

/// The window over one text block, `goal`.
pub fn text(words: &str) -> MediaWin {
    MediaWin::over(document(vec![text_block("goal", words)]), SIZE, files())
}

/// A decision, `store`, with these words in its question and in its options.
pub fn choice(question: &str, options: [&str; 2], reason: &str) -> Block {
    let option = |(i, text): (usize, &&str)| DecisionOption {
        id: None,
        label: format!("Way {i}"),
        text: (*text).into(),
    };
    Block {
        content: Content::Decision(Decision {
            question: question.into(),
            options: options.iter().enumerate().map(option).collect(),
            chosen: None,
            own: None,
            recommended: None,
            reason: reason.into(),
            decided_by: Author::Agent,
            confirmed_at: None,
            waits: None,
            product: false,
        }),
        ..text_block("store", "")
    }
}

pub fn decision(question: &str, options: [&str; 2], reason: &str) -> MediaWin {
    MediaWin::over(document(vec![choice(question, options, reason)]), SIZE, files())
}
