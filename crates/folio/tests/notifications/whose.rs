//! Whose a change of a real file is: the agent's is news; what the person writes in folio or in a
//! plain editor is not.

use folio::host::{self, DocFile};
use folio_core::{Attrs, Content, Decision, DecisionOption, Kind, NewBlock, Op, WaitReason};
use folio_ui::NotificationMode;

use crate::common::{Sandbox, sandbox};
use crate::fake::{Opened, System, Win, clock};

const PLAN: &str = "---
folio: 1
title: Notes
---

## Goal {#goal}

Notes stay here.

## Store {#store .decision waits=scope}

Where do the notes live?

- [ ] a) In a file
- [ ] b) In a database
- own:

## Later {#later .rewrite}

Nobody knows yet.
";

struct Desk {
    s: Sandbox,
    doc: DocFile,
    system: System,
    w: Win,
}

fn open(text: &str) -> Desk {
    let s = sandbox();
    std::fs::write(s.path().join("plan.md"), text).unwrap();
    let doc = s.doc("plan.md");
    let system = System::default();
    let mut w = Win::open(&doc, &system, &Opened::default());
    w.rt.update(|s, _| s.set_notification_mode(NotificationMode::All));
    Desk { s, doc, system, w }
}

impl Desk {
    fn op(&self, op: Op) {
        host::apply(&self.doc, op, clock()).unwrap();
    }

    /// The agent gives a block other words; of a decision only the question.
    fn revise(&self, block: &str, words: &str) {
        let all = host::load(&self.doc).unwrap();
        let b = all.document().block(block).unwrap();
        let mut content = b.content.clone();
        match &mut content {
            Content::Text { text } => *text = words.into(),
            Content::Decision(d) => d.question = words.into(),
        }
        self.op(Op::agent(Kind::Revise {
            block: block.into(),
            base: b.content_version(),
            content,
            depends_on: None,
            heading: None,
        }));
    }

    /// The person writes in a plain editor.
    fn by_hand(&self, from: &str, to: &str) {
        let text = std::fs::read_to_string(&*self.doc).unwrap();
        assert!(text.contains(from), "{text}");
        std::fs::write(&*self.doc, text.replace(from, to)).unwrap();
    }

    /// What went out by the end of a batch: how many, and the words of the last one.
    fn sent(&mut self) -> (usize, String) {
        self.w.read();
        self.w.after(2.0);
        self.w.after(2.0);
        let asked = self.system.asked();
        let last = asked.requests.last().map(|r| r.body.clone());
        (asked.requests.len(), last.unwrap_or_default())
    }
}

fn new_decision(id: &str) -> Kind {
    let option = |label: &str| DecisionOption {
        id: None,
        label: label.into(),
        text: "This one.".into(),
    };
    Kind::Add {
        after: None,
        block: NewBlock {
            id: id.into(),
            section: None,
            heading: Some("One more".into()),
            attrs: Attrs::default(),
            depends_on: Vec::new(),
            content: Content::Decision(Decision {
                question: "Which one?".into(),
                options: ["This", "That"].map(option).to_vec(),
                chosen: None,
                own: None,
                recommended: Some(0),
                reason: "It is small.".into(),
                decided_by: folio_core::Author::Agent,
                confirmed_at: None,
                waits: Some(WaitReason::Scope),
                product: false,
            }),
        },
    }
}

#[test]
fn a_decision_the_agent_adds_or_changes_is_news() {
    let mut d = open(PLAN);
    assert_eq!(d.sent().0, 0);
    d.op(Op::agent(new_decision("more")));
    assert_eq!(d.sent(), (1, "Waiting decisions: 1".into()));
    // While that one is not read yet.
    d.revise("store", "Where do the notes live now?");
    assert_eq!(d.sent(), (2, "Waiting decisions: 1".into()));
    d.revise("store", "Where do they live after all?");
    assert_eq!(d.sent(), (3, "Waiting decisions: 1".into()));
    assert_eq!(d.sent().0, 3, "nothing is new since");
}

#[test]
fn a_block_the_agent_rewrites_is_news() {
    let mut d = open(PLAN);
    d.revise("goal", "Notes stay on this computer.");
    assert_eq!(d.sent().0, 0, "nobody waited for this one");
    d.revise("later", "Then the notes move.");
    assert_eq!(d.sent(), (1, "Finished edits: 1".into()));
}

#[test]
fn what_a_person_writes_is_no_news_in_folio_or_in_a_plain_editor() {
    let mut d = open(PLAN);
    d.op(Op::person(Kind::Edit {
        block: "later".into(),
        base: None,
        text: "I know it myself.".into(),
    }));
    d.by_hand("Where do the notes live?", "Where do my notes live?");
    assert_eq!(d.sent().0, 0);
    let mine = "\n## Mine {#mine .decision waits=scope}\n\nShall we?\n\n- [ ] a) Yes\n- [ ] b) No\n- own:\n";
    let text = std::fs::read_to_string(&*d.doc).unwrap();
    std::fs::write(&*d.doc, format!("{text}{mine}")).unwrap();
    assert_eq!(d.sent().0, 0);
    // Also over a change of the agent that nobody read.
    d.revise("store", "Where do the notes live now?");
    assert_eq!(d.sent().0, 1);
    d.by_hand("Where do the notes live now?", "Where do my notes live now?");
    assert_eq!(d.sent().0, 1);
}

/// folio writes the document first and then whose the change was: a window may look between them.
#[test]
fn a_change_seen_before_the_note_of_whose_it_is_comes_with_that_note() {
    let mut d = open(PLAN);
    d.op(Op::agent(new_decision("more")));
    let note = d.doc.state().join("changes.json");
    let aside = d.s.path().join("aside");
    std::fs::rename(&note, &aside).unwrap();
    assert_eq!(d.sent().0, 0);
    std::fs::rename(&aside, &note).unwrap();
    assert_eq!(d.sent(), (1, "Waiting decisions: 1".into()));
    assert_eq!(d.sent().0, 1);
}

#[test]
fn a_change_told_of_while_the_file_is_away_comes_when_it_is_back() {
    let mut d = open(PLAN);
    d.op(Op::agent(new_decision("more")));
    d.w.read();
    let aside = d.s.path().join("aside.md");
    std::fs::rename(&*d.doc, &aside).unwrap();
    assert_eq!(d.sent().0, 0);
    std::fs::rename(&aside, &*d.doc).unwrap();
    assert_eq!(d.sent(), (1, "Waiting decisions: 1".into()));
    assert_eq!(d.sent().0, 1);
}
