//! What the agent changed since the person read it, through the real binary and real files in the
//! test's own folder: whose words are marked, what clears a mark, the reasons the agent gave, what
//! `folio remove` refuses, and that reading the changes changes nothing else.

mod common;
#[path = "block_changes/docs.rs"]
mod docs;
#[path = "block_changes/reasons.rs"]
mod reasons;
#[path = "block_changes/remove.rs"]
mod remove;
#[cfg(feature = "window")]
#[path = "block_changes/window.rs"]
mod window;

use std::path::PathBuf;

use common::{Run, folio};
use folio::host::{self, HostError, changes};
use folio_core::{
    BlockChange, Body, ChangeKind, Choice, Content, Document, Kind, NewBlock, Op, Passage, Question, Tldr,
};
use rstest::rstest;
use tempfile::TempDir;

/// A plan nobody has changed yet, with an attribute, a class and a key folio does not know.
pub const PLAN: &str = "---
folio: 1
title: Notes
owner: someone
---

## Goal {#goal .wide note=\"keep me\"}

Keep every note in one place.

## Store {#store .decision by=agent}

Where do notes live?

- [x] a) SQLite: one file {rec}
- [ ] b) Files: one per note
- own:

Copying is easy.

## Steps {#steps depends_on=store}

Write the reader, then the writer.

## Later {#later}

Think about search.
";

/// A document in its own folder.
pub struct Plan {
    dir: TempDir,
}

impl Plan {
    pub fn new(text: &str) -> Plan {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("plan.md"), text).unwrap();
        Plan { dir }
    }

    pub fn file(&self) -> PathBuf {
        self.dir.path().join("plan.md")
    }

    pub fn beside(&self, name: &str) -> PathBuf {
        self.dir.path().join(".folio").join(name)
    }

    pub fn text(&self) -> String {
        std::fs::read_to_string(self.file()).unwrap()
    }

    /// Writes over the file as a plain editor does.
    pub fn by_hand(&self, from: &str, to: &str) {
        let text = self.text();
        assert!(text.contains(from), "no {from:?} in {text}");
        std::fs::write(self.file(), text.replacen(from, to, 1)).unwrap();
    }

    pub fn document(&self) -> Document {
        host::read(&self.file()).unwrap().doc
    }

    pub fn version(&self, block: &str) -> String {
        self.document().block(block).unwrap().content_version().to_string()
    }

    pub fn try_run(&self, args: &[&str]) -> Run {
        folio(self.dir.path(), args, None)
    }

    pub fn run(&self, args: &[&str]) -> Run {
        let r = self.try_run(args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.err);
        r
    }

    pub fn revise(&self, block: &str, text: &str) -> Run {
        self.run(&["revise", "plan.md", block, "--base", &self.version(block), text])
    }

    pub fn person(&self, kind: Kind) {
        host::apply(&self.file(), Op::person(kind), 5).unwrap();
    }

    pub fn edit(&self, block: &str, text: &str) {
        self.person(Kind::Edit {
            block: block.into(),
            base: None,
            text: text.into(),
        });
    }

    pub fn changes(&self) -> Vec<BlockChange> {
        changes::list(&self.file()).unwrap()
    }

    pub fn kinds(&self) -> Vec<(String, ChangeKind)> {
        self.changes().into_iter().map(|c| (c.block, c.kind)).collect()
    }

    /// The only change: the words to compare, then and now.
    pub fn only(&self) -> (String, String) {
        match self.changes().as_slice() {
            [c] => (words(c.before.as_ref()), words(c.now.as_ref())),
            all => panic!("not one change: {all:?}"),
        }
    }
}

pub fn words(p: Option<&Passage>) -> String {
    match p.map(|p| &p.body) {
        Some(Body::Text(t)) => t.clone(),
        Some(Body::Decision(q)) => q.question.clone(),
        None => String::new(),
    }
}

fn question(p: &Option<Passage>) -> &Question {
    match p.as_ref().map(|p| &p.body) {
        Some(Body::Decision(q)) => q,
        other => panic!("no decision: {other:?}"),
    }
}

use ChangeKind::{Added, Changed, Removed};

#[test]
fn a_file_with_no_history_starts_clean_and_the_agents_edits_of_it_are_kept() {
    let p = Plan::new(PLAN);
    assert!(p.changes().is_empty());
    p.revise("goal", "Keep every note in one folder.");
    p.run(&[
        "add",
        "plan.md",
        "risks",
        "--after",
        "goal",
        "--heading",
        "Risks",
        "None yet.",
    ]);
    p.run(&["remove", "plan.md", "later", "--base", &p.version("later")]);
    let all = p.changes();
    assert_eq!(
        p.kinds(),
        [
            ("goal".to_string(), Changed),
            ("risks".to_string(), Added),
            ("later".to_string(), Removed)
        ]
    );
    assert_eq!(words(all[0].before.as_ref()), "Keep every note in one place.");
    assert_eq!(
        (&all[1].before, words(all[1].now.as_ref())),
        (&None, "None yet.".into())
    );
    assert_eq!(all[2].before.as_ref().unwrap().heading.as_deref(), Some("Later"));
    assert_eq!((&all[2].now, all[2].after.as_deref()), (&None, Some("steps")));
    let text = p.text();
    assert!(
        text.contains("owner: someone") && text.contains(".wide note=\"keep me\""),
        "{text}"
    );
}

#[test]
fn a_block_counts_once_against_what_was_read_last() {
    let p = Plan::new(PLAN);
    p.revise("goal", "Keep every note in one folder.");
    p.revise("goal", "Keep all notes in one folder.");
    assert_eq!(
        p.only(),
        (
            "Keep every note in one place.".into(),
            "Keep all notes in one folder.".into()
        )
    );
    p.revise("goal", "Keep every note in one place.");
    assert!(p.changes().is_empty(), "it reads as before");
}

#[test]
fn an_unread_addition_that_goes_leaves_no_mark() {
    let p = Plan::new(PLAN);
    p.run(&["add", "plan.md", "risks", "None yet."]);
    p.revise("risks", "One: time.");
    assert_eq!(p.kinds(), [("risks".to_string(), Added)]);
    p.run(&["remove", "plan.md", "risks", "--base", &p.version("risks")]);
    assert!(p.changes().is_empty());
    assert_eq!(p.document().blocks.len(), 4);
}

#[test]
fn a_removed_block_that_comes_back_is_compared_with_what_was_read() {
    let p = Plan::new(PLAN);
    p.run(&["remove", "plan.md", "later", "--base", &p.version("later")]);
    let back = |text: &str| p.run(&["add", "plan.md", "later", "--heading", "Later", text]);
    back("Think about sync.");
    assert_eq!(p.kinds(), [("later".to_string(), Changed)]);
    assert_eq!(p.only(), ("Think about search.".into(), "Think about sync.".into()));
    p.revise("later", "Think about search.");
    assert!(p.changes().is_empty());
}

#[test]
fn removed_blocks_keep_their_places_while_others_come_and_go() {
    let p = Plan::new(&PLAN.replace(" depends_on=store", ""));
    for block in ["steps", "store"] {
        p.run(&["remove", "plan.md", block, "--base", &p.version(block)]);
    }
    p.run(&["add", "plan.md", "end", "The end."]);
    p.by_hand("## Later", "## Mine {#mine}\n\nBy hand.\n\n## Later");
    let places: Vec<_> = p.changes().into_iter().map(|c| (c.block, c.after)).collect();
    let goal = || Some("goal".to_string());
    assert_eq!(
        places,
        [
            ("store".to_string(), goal()),
            ("steps".to_string(), goal()),
            ("end".to_string(), None)
        ]
    );
    p.run(&["remove", "plan.md", "goal", "--base", &p.version("goal")]);
    let first: Vec<_> = p.changes().into_iter().take(3).map(|c| (c.block, c.after)).collect();
    assert_eq!(first, ["goal", "store", "steps"].map(|b| (b.to_string(), None)));
}

/// Every way the person changes a document.
#[rstest]
#[case::edit_in_the_window(|p: &Plan| p.edit("goal", "Mine."))]
#[case::as_person_add(|p: &Plan| { p.run(&["--as", "person", "add", "plan.md", "mine", "My words."]); })]
#[case::as_person_remove(|p: &Plan| { p.run(&["--as", "person", "remove", "plan.md", "later", "--base", &p.version("later")]); })]
#[case::as_person_pick(|p: &Plan| { p.run(&["--as", "person", "pick", "plan.md", "store", "b"]); })]
#[case::own_answer(|p: &Plan| { p.run(&["pick", "plan.md", "store", "--own", "On paper."]); })]
#[case::by_hand(|p: &Plan| p.by_hand("in one place", "on one shelf"))]
#[case::a_block_by_hand(|p: &Plan| p.by_hand("## Later", "## Mine {#mine}\n\nBy hand.\n\n## Later"))]
#[case::a_block_taken_out_by_hand(|p: &Plan| p.by_hand("## Later {#later}\n\nThink about search.\n", ""))]
#[case::an_accepted_suggestion(|p: &Plan| {
    p.run(&["ask", "plan.md", "goal", "--quote", "one place", "which?"]);
    p.run(&["suggest", "plan.md", "--to", "t0001.1", "--base", &p.version("goal"), "a folder"]);
    let id = p.document().threads[0].suggestions[0].id.to_string();
    p.run(&["accept", "plan.md", &id]);
})]
fn what_the_person_does_makes_no_mark(#[case] act: fn(&Plan)) {
    let p = Plan::new(PLAN);
    let before = p.document();
    act(&p);
    assert_ne!(p.document(), before);
    assert!(p.changes().is_empty());
    // And none of it is the agent's when the agent changes something else after it.
    p.revise("steps", "Write the reader.");
    assert_eq!(p.kinds(), [("steps".to_string(), Changed)]);
}

#[test]
fn in_a_block_both_changed_only_the_agents_words_differ() {
    let p = Plan::new(PLAN);
    p.revise("goal", "Keep every single note in one folder.");
    // In another place, in the middle of the agent's words, and over them.
    p.edit("goal", "Please keep every lone note in one folder.");
    assert_eq!(p.only().0, "Please keep every lone note in one place.");
    p.by_hand("one folder.", "one box.");
    assert!(
        p.changes().is_empty(),
        "the person wrote over the last of the agent's words"
    );
    p.revise("goal", "Please keep every lone note in one strong box.");
    p.edit("goal", "Please keep every lone note in one strong box, closed.");
    let (before, now) = p.only();
    assert_eq!(before, "Please keep every lone note in one box, closed.");
    assert_eq!(now, "Please keep every lone note in one strong box, closed.");
}

#[test]
fn words_of_the_person_in_an_added_block_are_not_the_agents() {
    let p = Plan::new(PLAN);
    p.run(&["add", "plan.md", "risks", "Little time and little money."]);
    p.edit("risks", "Little time and no money.");
    assert_eq!(p.kinds(), [("risks".to_string(), Added)]);
    assert_eq!(p.only(), ("no".into(), "Little time and no money.".into()));
    p.edit("risks", "None at all.");
    assert!(p.changes().is_empty(), "every word of it is the person's now");
}

#[test]
fn a_decision_is_compared_part_by_part_without_the_persons_choice() {
    let p = Plan::new(PLAN);
    p.revise(
        "store",
        "Where do all notes live?\n\n- [x] a) SQLite: one file {rec}\n- [ ] b) Files: a folder of them\n- [ ] c) Paper: a box\n\nCopying is easy.",
    );
    p.run(&["--as", "person", "pick", "plan.md", "store", "c"]);
    let all = p.changes();
    let (before, now) = (question(&all[0].before), question(&all[0].now));
    assert_eq!(before.question, "Where do notes live?");
    let texts: Vec<_> = before
        .options
        .iter()
        .map(|o| (o.label.as_str(), o.text.as_str()))
        .collect();
    assert_eq!(texts, [("a", "SQLite: one file"), ("b", "Files: one per note")]);
    assert_eq!(
        before.choice,
        Some(Choice::Option("c".into())),
        "the person's choice is no change"
    );
    assert!(before.same_choice(&before.choice, now, &now.choice));
    // The agent's own choice is one.
    let p = Plan::new(PLAN);
    p.run(&["pick", "plan.md", "store", "b"]);
    let all = p.changes();
    assert_eq!(question(&all[0].before).choice, Some(Choice::Option("a".into())));
}

#[test]
fn an_op_that_changes_nothing_leaves_no_mark() {
    let p = Plan::new(PLAN);
    let old = p.version("goal");
    p.edit("goal", "Mine.");
    let (text, kept) = (p.text(), p.beside("plan.md.changes.json"));
    let stale = p.try_run(&["revise", "plan.md", "goal", "--base", &old, "Theirs."]);
    let exists = p.try_run(&["add", "plan.md", "goal", "Again."]);
    let bad = p.try_run(&[
        "revise",
        "plan.md",
        "store",
        "--base",
        &p.version("store"),
        "One?\n\n- [x] a) One",
    ]);
    assert_eq!(
        (stale.code, exists.code, bad.code),
        (5, 4, 2),
        "{}{}{}",
        stale.err,
        exists.err,
        bad.err
    );
    assert_eq!(p.text(), text);
    assert!(p.changes().is_empty() && !kept.exists());
    // The same words again, or only what a block depends on.
    p.revise("later", "Think about search.");
    p.run(&[
        "revise",
        "plan.md",
        "later",
        "--base",
        &p.version("later"),
        "--depends-on",
        "goal",
        "Think about search.",
    ]);
    assert!(p.changes().is_empty() && !kept.exists());
}

#[test]
fn a_clash_leaves_no_mark_and_beside_one_only_what_was_written_is_marked() {
    let p = Plan::new(PLAN);
    let base = p.version("goal");
    // folio wrote the file once, so an editor's change shows.
    p.run(&["add", "plan.md", "end", "The end."]);
    let read = p
        .changes()
        .into_iter()
        .map(|c| (c.block, c.version))
        .collect::<Vec<_>>();
    changes::acknowledge(&p.file(), &read).unwrap();
    p.by_hand("in one place", "on one shelf");
    let text = p.text();
    let r = p.try_run(&["revise", "plan.md", "goal", "--base", &base, "Keep all notes."]);
    assert_eq!(r.code, 5, "{}", r.err);
    assert_eq!(p.text(), text);
    assert!(p.changes().is_empty());
    // The agent writes the whole document anew: the block edited by hand stays, the others change.
    let block = |id: &str, words: &str| NewBlock {
        id: id.into(),
        section: None,
        heading: None,
        attrs: Default::default(),
        depends_on: Vec::new(),
        content: Content::Text { text: words.into() },
    };
    p.by_hand("The end.", "The end by hand.");
    let write = Kind::Write {
        tldr: Tldr::default(),
        blocks: vec![block("later", "Think about sync."), block("end", "The very end.")],
    };
    let out = host::apply(&p.file(), Op::agent(write), 9);
    assert!(matches!(out, Err(HostError::Clash { .. })), "{out:?}");
    assert!(p.text().contains("The end by hand."));
    let marked = [
        ("goal", Removed),
        ("store", Removed),
        ("steps", Removed),
        ("later", Changed),
    ];
    assert_eq!(
        p.kinds(),
        marked.map(|(b, k)| (b.to_string(), k)),
        "not the block that clashed"
    );
}

#[test]
fn a_new_text_over_the_file_starts_clean_and_a_formatted_one_keeps_its_marks() {
    let p = Plan::new(PLAN);
    p.revise("goal", "Keep all notes.");
    p.run(&["fmt", "plan.md"]);
    assert_eq!(p.kinds(), [("goal".to_string(), Changed)]);
    p.run(&["new", "plan.md", "--force", "## Goal {#goal}\n\nAnother plan."]);
    assert!(p.changes().is_empty());
}

#[test]
fn a_record_this_folio_cannot_read_stays_as_it_is_and_the_op_is_made() {
    let p = Plan::new(PLAN);
    p.revise("goal", "Keep all notes.");
    let record = p.beside("plan.md.changes.json");
    let newer = std::fs::read_to_string(&record)
        .unwrap()
        .replace("\"folio_changes\": 1", "\"folio_changes\": 2");
    std::fs::write(&record, &newer).unwrap();
    let r = p.revise("later", "Think about sync.");
    assert!(r.err.contains("the window will not mark it"), "{}", r.err);
    assert!(p.text().contains("Think about sync."));
    assert_eq!(std::fs::read_to_string(&record).unwrap(), newer);
    assert!(changes::list(&p.file()).is_err());
}

#[test]
fn files_with_one_stem_have_their_own_changes() {
    let p = Plan::new(PLAN);
    let other = p.dir.path().join("plan.markdown");
    std::fs::write(&other, PLAN).unwrap();
    p.revise("goal", "Keep all notes.");
    assert!(changes::list(&other).unwrap().is_empty());
}
