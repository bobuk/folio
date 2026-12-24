//! The versions of a block and ⌘Z in the window: over a host in memory with CM's rules, versions
//! the test gives and a record of what the window asked and did, and over a host that knows none
//! of it.

mod common;
#[path = "common/media.rs"]
mod held;

#[path = "history_window/legacy.rs"]
mod legacy;
#[path = "history_window/pictures.rs"]
mod pictures;
#[path = "history_window/undo.rs"]
mod undo;
#[path = "history_window/versions.rs"]
mod versions;

use common::*;
use folio_core::{
    Author, Block, BlockHistory, Cause, Content, Decision, DecisionOption, Document, Passage, Policy, Version, Writer,
};
use folio_ui::MemoryHost;

/// A decision the agent made itself.
fn decision(id: &str, question: &str, chosen: Option<usize>) -> Block {
    let option = |label: &str, text: &str| DecisionOption {
        id: None,
        label: label.into(),
        text: text.into(),
    };
    Block {
        content: Content::Decision(Decision {
            question: question.into(),
            options: vec![option("Table", "one file"), option("Folder", "one per note")],
            recommended: Some(0),
            chosen,
            own: None,
            reason: "Copying is easy.".into(),
            decided_by: Author::Agent,
            confirmed_at: None,
            waits: None,
            product: false,
        }),
        heading: Some("Store".into()),
        ..text_block(id, "")
    }
}

fn plan() -> Document {
    let steps = Block {
        depends_on: vec!["store".into()],
        heading: Some("Steps".into()),
        ..text_block("steps", "Write the reader.")
    };
    Document {
        blocks: vec![
            text_block("goal", "Keep notes together."),
            decision("store", "Where do notes live?", Some(0)),
            steps,
        ],
        ..Document::default()
    }
}

/// A host with CM's rules that keeps versions.
fn host() -> MemoryHost {
    MemoryHost::new(plan(), Policy::cm())
        .with_history()
        .with_navigation()
        .with_decision_parts()
}

fn opened(host: &MemoryHost) -> Win {
    open(host.clone(), None, SIZE)
}

fn said(text: &str) -> Option<Passage> {
    Some(Passage::of(&text_block("x", text)))
}

fn version(id: u64, by: Writer, cause: Cause, words: Option<Passage>) -> Version {
    Version {
        id,
        // 2026-03-01, a minute for each version.
        at: 1_772_323_200 + id as i64 * 60,
        by,
        cause,
        reasons: Vec::new(),
        words,
    }
}

/// The versions of `goal`, the last one as it is now.
fn versions() -> BlockHistory {
    BlockHistory {
        versions: vec![
            version(3, Writer::Agent, Cause::Written, said("Keep notes together.")),
            version(2, Writer::Unknown, Cause::Found, said("Keep notes in a box.")),
            version(1, Writer::Person, Cause::First, said("Keep letters together.")),
        ],
        ..BlockHistory::default()
    }
}

/// The words struck and highlighted in the element keyed `key`.
fn marked(w: &Win, key: &str) -> String {
    w.words(key)
}

fn body(w: &Win, block: &str) -> String {
    w.host.document().block(block).unwrap().text()
}
