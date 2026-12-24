//! Threads that follow their words in a file (SPEC §3, §4): opening writes nothing, the next
//! save keeps where the words went, a reply made at the same time stays, and what a thread has
//! goes with it.

#[path = "anchor_files/window.rs"]
mod window;

use std::path::{Path, PathBuf};

use folio::host::merge::merge3;
use folio::host::{self, HostError, Paths};
use folio::window::FileHost;
use folio_core::markdown::{canonical, parse};
use folio_core::{
    CharRange, Document, Kind, MessageId, MessageKind, Op, PartKind, PartRange, SuggestionStatus, ThreadId,
};
use folio_ui::Host;

const HOME: &str = "The baker tests a new oven during the first week.";
const FILE: &str = "---\nfolio: 1\nstate: open\n---\n\n## Kitchen {#a}\n\nThe baker tests a new oven during the first week.\n\nOrder flour on Monday.\n\n## Shop {#b}\n\nThe counter opens at seven.\n\n### 1. Paper {#d .decision waits=norec}\n\nWhich paper do we order?\n\n- [ ] a) plain sheets\n- [ ] b) recycled sheets\n\nThe grey one is cheaper.\n";

struct Desk {
    _dir: tempfile::TempDir,
    file: PathBuf,
}

/// A file with a question on «a new oven», an answer and a suggestion, all made by folio.
fn desk() -> Desk {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plan.md");
    host::replace(&file, FILE).unwrap();
    let d = Desk { _dir: dir, file };
    d.apply(Op::person(Kind::Ask {
        thread: None,
        block: "a".into(),
        range: Some(range(&d.doc(), "a", "a new oven")),
        text: "Which one?".into(),
        kind: MessageKind::Instruction,
    }));
    d.apply(Op::agent(Kind::Answer {
        thread: t(1),
        to: Some(MessageId::new(t(1), 1)),
        text: "The big one.".into(),
    }));
    d.apply(Op::agent(Kind::Suggest {
        thread: t(1),
        id: None,
        to: None,
        base: d.doc().block("a").unwrap().content_version(),
        text: "the old oven".into(),
    }));
    d
}

impl Desk {
    fn apply(&self, op: Op) -> host::Applied {
        host::apply(&self.file, op, 1).unwrap()
    }

    /// The document as a new window reads it.
    fn doc(&self) -> Document {
        host::load(&self.file).unwrap().into_document()
    }

    fn text(&self) -> String {
        read(&self.file)
    }

    /// An editor that knows nothing of folio changes the text.
    fn by_hand(&self, from: &str, to: &str) {
        let text = self.text();
        assert!(text.contains(from), "{text}");
        std::fs::write(&self.file, text.replacen(from, to, 1)).unwrap();
    }

    /// The paragraph of the thread goes to the shop; the lines of the thread stay.
    fn move_words(&self) {
        self.by_hand(&format!("{HOME}\n\n"), "");
        self.by_hand("at seven.\n", &format!("at seven.\n\n{HOME}\n"));
    }

    fn accept(&self) -> Result<host::Applied, HostError> {
        let doc = self.doc();
        let s = &doc.threads[0].suggestions[0];
        let op = Op::person(Kind::Accept {
            suggestion: s.id.clone(),
            base: s.base,
        });
        host::apply(&self.file, op, 9)
    }
}

fn read(file: &Path) -> String {
    std::fs::read_to_string(file).unwrap()
}

fn t(n: u32) -> ThreadId {
    ThreadId::from_number(n).unwrap()
}

fn range(d: &Document, block: &str, words: &str) -> CharRange {
    let text = d.block(block).unwrap().text();
    let start = text[..text.find(words).unwrap()].chars().count();
    CharRange {
        start,
        end: start + words.chars().count(),
    }
}

fn reply(text: &str) -> Op {
    Op::person(Kind::Reply {
        thread: t(1),
        text: text.into(),
        kind: MessageKind::Question,
    })
}

fn texts(d: &Document) -> Vec<&str> {
    d.threads[0].messages.iter().map(|m| m.text.as_str()).collect()
}

/// The words the thread is on now and their block.
fn place(d: &Document) -> (String, String) {
    let at = d.find(&d.threads[0].anchor);
    let at = at.target().unwrap_or_else(|| panic!("{at:?}"));
    let anchor = d.anchor_at(at).unwrap();
    (anchor.block, anchor.quote)
}

fn at(block: &str, words: &str) -> (String, String) {
    (block.into(), words.into())
}

#[test]
fn opening_a_file_with_moved_words_leaves_its_bytes() {
    let d = desk();
    d.move_words();
    let before = d.text();
    let window = FileHost::new(&d.file);
    let shown = window.snapshot().document;
    assert_eq!(place(&shown), at("b", "a new oven"));
    assert_eq!(shown.threads[0].block(), "b", "the window has the thread at its words");
    host::pending(&d.file).unwrap();
    // The person looked at every block: that is no change of the document.
    window.apply(Op::person(Kind::Seen { blocks: vec![] })).unwrap();
    assert_eq!(d.text(), before);
}

#[test]
fn the_next_save_keeps_where_the_words_went_with_all_the_thread_has() {
    let d = desk();
    let old = d.doc().threads[0].clone();
    d.move_words();
    d.apply(reply("And the small one?"));
    let raw = parse(&d.text());
    assert_eq!(raw.doc.threads[0].block(), "b", "the file has it at the words");
    assert!(raw.diagnostics.is_empty(), "{:?}", raw.diagnostics);
    let now = d.doc();
    assert_eq!(place(&now), at("b", "a new oven"));
    assert_eq!(texts(&now), ["Which one?", "The big one.", "And the small one?"]);
    assert_eq!(now.threads[0].messages[..2], old.messages[..]);
    assert_eq!(now.threads[0].open_instructions().count(), 1);
    assert_eq!(now.threads[0].suggestions[0].text, "the old oven");
}

#[test]
fn small_edits_one_after_another_are_followed_from_save_to_save() {
    let d = desk();
    for (n, (from, to, words)) in [
        ("a new oven", "a new gas oven", "a new gas oven"),
        ("a new gas oven", "a *new* gas oven", "a *new* gas oven"),
        ("a *new* gas oven", "a *new* large gas oven", "a *new* large gas oven"),
    ]
    .into_iter()
    .enumerate()
    {
        d.by_hand(&format!("tests {from}"), &format!("tests {to}"));
        d.apply(reply(&format!("{n}")));
        assert_eq!(parse(&d.text()).doc.threads[0].anchor.quote, words);
    }
    assert_eq!(texts(&d.doc()).len(), 5);
}

#[test]
fn uncertain_words_stay_as_they_were_written_through_a_save() {
    let d = desk();
    d.by_hand(&format!("{HOME}\n\n"), "");
    let line = |text: &str| text.lines().find(|l| l.contains("#t0001.1")).unwrap().to_owned();
    let before = line(&d.text());
    d.apply(reply("Where did it go?"));
    assert_eq!(line(&d.text()), before);
    let now = d.doc();
    assert!(now.find(&now.threads[0].anchor).uncertain());
    assert_eq!(now.threads[0].anchor.quote, "a new oven");
}

#[test]
fn a_thread_moved_by_the_person_and_a_reply_by_hand_at_that_time_both_stay() {
    let d = desk();
    let shown = d.doc();
    // The reply is in the file, not in what folio wrote last: the write merges.
    d.by_hand(
        "a> The big one.\n",
        "a> The big one.\nq> {#t0001.3 kind=question}\nq> Really?\n",
    );
    assert_ne!(read(&Paths::of(&d.file).base()), d.text());
    let op = Op::person(Kind::Reanchor {
        thread: t(1),
        range: Some(range(&shown, "b", "at seven")),
        block: Some("b".into()),
        base: Some(shown.block("b").unwrap().content_version()),
    });
    let done = d.apply(op);
    assert!(done.conflict.is_none() && done.lost.is_empty());
    let now = d.doc();
    assert_eq!(place(&now), at("b", "at seven"));
    assert_eq!(texts(&now), ["Which one?", "The big one.", "Really?"]);
    assert_eq!(now.threads[0].suggestions[0].status, SuggestionStatus::Stale);
}

#[test]
fn a_reply_merges_with_a_thread_an_editor_moved() {
    let d = desk();
    // The lines of the thread go to the other block with its words.
    let text = d.text();
    let from = text.find("q> {#t0001.1").unwrap();
    let to = from + text[from..].find("\n\n").unwrap() + 2;
    let lines = text[from..to].to_owned();
    d.by_hand(&lines, "");
    d.move_words();
    d.by_hand(&format!("{HOME}\n"), &format!("{HOME}\n\n{}\n", lines.trim_end()));
    assert_eq!(parse(&d.text()).doc.threads[0].block(), "b");
    let done = d.apply(reply("And then?"));
    assert!(done.conflict.is_none() && done.lost.is_empty());
    let now = d.doc();
    assert_eq!(place(&now), at("b", "a new oven"));
    assert_eq!(texts(&now), ["Which one?", "The big one.", "And then?"]);
    assert_eq!(
        now.threads[0].suggestions[0].status,
        SuggestionStatus::Stale,
        "it was made for the other block"
    );
}

#[test]
fn three_versions_merge_a_move_with_a_reply_and_a_close() {
    let d = desk();
    let base = parse(&d.text()).doc;
    let mut moved = base.clone();
    let anchor = folio_core::Anchor::capture("b", &base.block("b").unwrap().text(), 0, 11).unwrap();
    moved.threads[0].move_to(anchor.clone());
    let policy = host::POLICY;
    let talked = folio_core::apply(&base, reply("Really?"), &policy).unwrap().document;
    let talked = folio_core::apply(&talked, Op::person(Kind::CloseThread { thread: t(1) }), &policy);
    let talked = talked.unwrap().document;
    for (disk, ours) in [(&moved, &talked), (&talked, &moved)] {
        let m = merge3(&base, disk, ours);
        assert!(
            m.clashes.is_empty() && m.lost.is_empty(),
            "{:?} {:?}",
            m.clashes,
            m.lost
        );
        let x = &m.doc.threads[0];
        assert_eq!((&x.anchor, x.closed()), (&anchor, true));
        assert_eq!(texts(&m.doc), ["Which one?", "The big one.", "Really?"]);
        assert_eq!(x.suggestions[0].status, SuggestionStatus::Stale);
    }
    let mut other = base.clone();
    other.threads[0].anchor.quote = "The counter".into();
    let m = merge3(&base, &moved, &other);
    assert_eq!(m.clashes, ["thread t0001"], "two places for one thread are a clash");
}

#[test]
fn a_suggestion_is_accepted_only_at_the_words_it_was_made_for() {
    let d = desk();
    d.accept().unwrap();
    assert!(
        d.text()
            .contains("The baker tests the old oven during the first week.\n\nOrder flour on Monday.\n")
    );
    for change in [
        |d: &Desk| d.move_words(),
        |d: &Desk| d.by_hand(&format!("{HOME}\n\n"), ""),
        |d: &Desk| d.by_hand("Order flour", "Order more flour"),
    ] {
        let d = desk();
        change(&d);
        let before = d.text();
        let err = d.accept().unwrap_err();
        assert_eq!(err.exit_code(), 5, "{err}");
        assert_eq!(d.text(), before, "a refusal writes nothing");
    }
}

#[test]
fn a_moved_thread_never_brings_its_suggestion_back() {
    let d = desk();
    // The shop gets the heading and the very text the suggestion was made on.
    let old = d.doc().block("a").unwrap().clone();
    d.move_words();
    d.by_hand("## Shop {#b}\n\nThe counter opens at seven.\n\n", "## Kitchen {#b}\n\n");
    d.by_hand(&format!("{HOME}\n"), &format!("{HOME}\n\nOrder flour on Monday.\n"));
    let now = d.doc();
    assert_eq!(now.block("b").unwrap().content_version(), old.content_version());
    assert_eq!(now.threads[0].block(), "b");
    assert!(d.accept().is_err());
    d.apply(reply("Save it."));
    assert!(d.text().contains("status=stale"), "{}", d.text());
    assert!(d.accept().is_err(), "nor after a save and a reload");
}

#[test]
fn a_thread_goes_to_a_part_of_a_decision_and_is_there_after_reopening() {
    let d = desk();
    let doc = d.doc();
    let decision = doc.block("d").unwrap().content.decision().unwrap();
    let words = PartRange::of_option(decision, PartKind::OptionText, 1, CharRange { start: 0, end: 8 }).unwrap();
    d.apply(Op::person(Kind::ReanchorPart {
        thread: t(1),
        words,
        block: Some("d".into()),
    }));
    let now = d.doc();
    assert_eq!(place(&now), at("d", "recycled"));
    assert!(d.text().contains("part=option_text option=o0001"));
    assert_eq!(texts(&now), ["Which one?", "The big one."]);
}

#[test]
fn a_done_document_keeps_the_words_of_its_result() {
    let d = desk();
    d.move_words();
    d.by_hand("state: open", "state: done\ndone_at: 5");
    let doc = d.doc();
    assert_eq!(doc.threads[0].block(), "a");
}

/// Files from before: a quote with no context, a context with no offset, an answer, a suggestion.
#[test]
fn old_files_with_threads_read_and_write_back_byte_for_byte() {
    let old = "---\r\nfolio: 1\r\ntitle: Old # kept\r\n---\r\n\r\n## A {#a note=x}\r\n\r\nPaint the fence green.\r\n\r\nq> {#t0001.1 «the fence»}\r\nq> why?\r\na> {#t0001.2 re=t0001.1}\r\na> because\r\n\r\nq> {#t0002.1 «green» ctx=\"fence |green|.\" shade=dark}\r\nq> dark?\r\ns> {#s0001 base=0123456789abcdef0123456789abcdef status=proposed}\r\ns> blue\r\n\r\nq> all of it?\r\n";
    let p = parse(old);
    assert!(!p.has_errors(), "{:?}", p.diagnostics);
    assert_eq!(p.print(&p.doc), old);
    assert_eq!(p.write(&p.doc).unwrap(), old);
    let mut same = p.doc.clone();
    same.settle_anchors();
    assert_eq!(
        p.write(&same)
            .unwrap()
            .replace("\r\n", "\n")
            .matches("«the fence»")
            .count(),
        1
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("old.md");
    std::fs::write(&file, old).unwrap();
    let doc = host::load(&file).unwrap().into_document();
    let on = |i: usize| doc.find(&doc.threads[i].anchor);
    assert!(on(0).target().is_some() && on(1).target().is_some());
    assert_eq!(on(2), folio_core::Found::WholeBlock { block: "a".into() });
    assert_eq!(read(&file), old);
    host::apply(&file, Op::person(Kind::CloseThread { thread: t(1) }), 2).unwrap();
    let now = read(&file);
    assert!(now.contains("title: Old # kept\r\n") && now.contains("shade=dark") && now.contains("s> blue\r\n"));
    let back = parse(&now).doc;
    assert_eq!(back.threads.len(), 3);
    let words = |d: &Document| -> Vec<String> {
        let all = d.threads.iter().flat_map(|t| &t.messages).map(|m| m.text.clone());
        all.collect()
    };
    assert_eq!(words(&back), words(&p.doc));
    assert_eq!(canonical(&back).blocks, canonical(&p.doc).blocks);
}
