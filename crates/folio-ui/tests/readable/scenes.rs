//! Pages with every kind of text in them.

use std::sync::Arc;

use folio_core::{
    Block, BlockChange, BlockHistory, Cause, ChangeKind, Choice, Content, Document, Kind, MessageId, MessageKind, Op,
    Passage, Policy, Reason, Report, ReportOutcome, Version, Writer,
};
use folio_ui::{Host, MemoryHost, Motion, sample};

use crate::common::*;
use crate::held::{Files, MediaWin, png};

/// A block with a list, a table, code, an image and links.
pub const MANY: &str = "First **bold** words.\n\n\
    - one thing\n- another thing\n\n\
    | Name | Size |\n|---|---|\n| kettle | seven cups |\n\n\
    ```rust\nlet cups = 7;\n```\n\n\
    ![A red box](images/red.png)\n\n\
    See [the site](https://example.com/page) and [the code](src/main.rs:12).";

/// The sample with that block, an own answer, a comment on words of two blocks and an instruction
/// with its report.
pub fn document() -> Document {
    let mut d = sample::document();
    d.preamble = "Before the blocks.".into();
    d.blocks.push(Block {
        heading: Some("All kinds".into()),
        ..text_block("many", MANY)
    });
    if let Some(Content::Decision(r)) = d.blocks.iter_mut().find(|b| b.id == "r1").map(|b| &mut b.content) {
        r.own = Some("My **own** answer".into());
        r.reason = "It is short.".into();
    }
    d
}

pub fn said(text: &str) -> Option<Passage> {
    Some(Passage::of(&text_block("x", text)))
}

/// Everything folio's own host has. Its window stands still: these tests are about words.
pub fn host() -> MemoryHost {
    let h = lively();
    h.set_motion(Motion::Still);
    h
}

pub fn lively() -> MemoryHost {
    let h = MemoryHost::new(document(), Policy::standalone())
        .with_decision_parts()
        .with_navigation()
        .with_instructions()
        .with_unfinished()
        .with_history();
    let say = |op| h.apply(op).unwrap();
    say(Op::person(Kind::Ask {
        thread: None,
        block: "many".into(),
        range: None,
        text: "Add a cup.".into(),
        kind: MessageKind::Instruction,
    }));
    say(Op::agent(Kind::Report {
        message: MessageId::new(tid(4), 1),
        activation: 1,
        report: Report {
            outcome: ReportOutcome::Completed,
            text: "The cup is there.".into(),
        },
    }));
    let version = |id: u64, by, cause, words| Version {
        id,
        at: 1_772_323_200 + id as i64 * 60,
        by,
        cause,
        reasons: vec![Reason::Decision {
            block: "r1".into(),
            option: None,
            choice: Choice::Option("folio".into()),
        }],
        words,
    };
    let versions = vec![
        version(2, Writer::Agent, Cause::Written, said("Now words.")),
        version(1, Writer::Person, Cause::First, said("Old words.")),
        version(0, Writer::Agent, Cause::First, None),
    ];
    h.set_history(
        "goal",
        BlockHistory {
            versions,
            ..BlockHistory::default()
        },
    );
    h.working(MessageId::new(tid(3), 1), "reads the notes", 999_990);
    h
}

fn files() -> Arc<Files> {
    let files = Files::default();
    files.put("images/red.png", png(300, 150, [200, 30, 30]), 1);
    Arc::new(files)
}

pub fn over(h: MemoryHost, size: (f32, f32)) -> MediaWin {
    let files = files();
    let h = h.with_images(files.clone());
    let mut m = MediaWin::with(h.clone(), h, size, files);
    m.all();
    m
}

/// The page with the history and one comparison open.
pub fn full() -> MediaWin {
    let mut m = over(host(), (980.0, 4200.0));
    m.w.press("history-goal");
    m.w.press("version-1");
    m.rest();
    m
}

/// The threads beside their words.
pub fn beside() -> MediaWin {
    over(host().with_threads_beside(), (1300.0, 4200.0))
}

/// What the agent changed since, with the reasons, open: a text, a decision with its options and a
/// block that is gone; and an error of the host.
pub fn changed() -> MediaWin {
    let h = host();
    let change = BlockChange {
        block: "store".into(),
        kind: ChangeKind::Changed,
        version: "v1".into(),
        before: said("It lived elsewhere."),
        now: h.document().block("store").map(Passage::of),
        after: None,
        reasons: vec![Reason::Text("The files were too many.".into())],
    };
    let decision = h.document().block("r1").cloned().unwrap();
    let mut old = decision.clone();
    if let Content::Decision(d) = &mut old.content {
        d.question = "How to name it?".into();
        d.options.truncate(1);
        d.options[0].text = "A name of one word.".into();
    }
    let options = BlockChange {
        block: "r1".into(),
        before: Some(Passage::of(&old)),
        now: Some(Passage::of(&decision)),
        reasons: Vec::new(),
        ..change.clone()
    };
    let gone = BlockChange {
        block: "notes".into(),
        kind: ChangeKind::Removed,
        before: said("It was here before."),
        now: None,
        after: Some("store".into()),
        ..options.clone()
    };
    h.set_changes(h.document(), vec![options, change, gone]);
    h.break_unfinished(Some("the disk is full"));
    let mut m = over(h, (980.0, 4200.0));
    for block in ["r1", "store", "notes"] {
        m.w.press(&format!("mark-{block}"));
        m.rest();
    }
    m
}

/// The agent wrote the block while the person edits it: both versions stand beside the field.
pub fn edited() -> MediaWin {
    let h = host();
    let mut m = over(h.clone(), (980.0, 4200.0));
    m.w.double_press("md-goal");
    let mut d = h.document();
    d.blocks.iter_mut().find(|b| b.id == "goal").unwrap().content = Content::Text {
        text: "The agent wrote **this** now.".into(),
    };
    h.set_document(d);
    m.rest();
    m.w.settle();
    assert!(m.w.has("edit-now"));
    m
}

/// The window of a host as CM's: none of the new drawings.
pub fn plain() -> MediaWin {
    let h = MemoryHost::new(sample::cm_draft(), Policy::cm()).with_narrow_quotes();
    let files = files();
    MediaWin::with(h.clone(), h, (980.0, 3000.0), files)
}
