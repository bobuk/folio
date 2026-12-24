//! A document to try on a phone (docs/phone.md):
//! `cargo run -p folio --example folio_phone -- FOLDER`
//! writes `picnic.md` into FOLDER: a plan of nobody, with decisions that wait, a recommendation,
//! an own answer, and a question and an instruction with answers made up here. It starts no agent,
//! changes no sharing and calls no service. A `picnic.md` that is there already stays as it is.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use folio_core::markdown::parse;
use folio_core::{
    CharRange, Document, Kind, MessageKind, Op, PartKind, PartRange, Policy, Report, ReportOutcome, ThreadId, apply,
};

pub const FILE: &str = "picnic.md";
const TEXT: &str = include_str!("folio_phone.md");

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (Some(dir), None) = (args.next(), args.next()) else {
        eprintln!("usage: folio_phone FOLDER");
        std::process::exit(2);
    };
    let file = prepare(Path::new(&dir))?;
    print!("{}", instructions(&file.canonicalize()?));
    Ok(())
}

/// What the person does next, with the commands as they stand.
pub fn instructions(file: &Path) -> String {
    let path = file.display().to_string();
    let name = format!("'{}'", path.replace('\'', r"'\''"));
    format!(
        "The document is {path}\n\n\
         1. Open it in folio:  folio open {name}\n\
         2. Press «Access from other devices» in the window, or do the same with commands:\n   \
            folio share address wss://ADDRESS_OF_YOUR_SERVICE\n   \
            folio share on {name}\n   \
            folio share invite {name}\n\
         3. Open the page of your service on the phone and take a picture of the code.\n\n\
         How to build and serve the page: docs/phone.md\n"
    )
}

/// Writes the document into `dir`, which is made when it is not there; nothing else is touched.
pub fn prepare(dir: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let file = dir.join(FILE);
    std::fs::File::create_new(&file)?.write_all(text().as_bytes())?;
    Ok(file)
}

/// The document with its discussion.
pub fn text() -> String {
    let parsed = parse(TEXT);
    let mut doc = parsed.doc.clone();
    let mut say = |op: Op| {
        let changes = apply(&doc, op, &Policy::standalone()).expect("the discussion fits the document");
        doc = changes.document;
    };
    let ask_goal = |thread, range, text: &str, kind| Kind::Ask {
        thread,
        block: "goal".into(),
        range,
        text: text.into(),
        kind,
    };
    let range = place(&parsed.doc, "goal", "a week before");
    let ask = "Is a week enough for people who work on Saturdays?";
    say(Op::person(ask_goal(thread(1), range, ask, MessageKind::Question)));
    say(Op::agent(answer(
        1,
        "Most can change a shift within four days, so a week is enough.",
    )));
    let range = place(&parsed.doc, "goal", "finds the group in a minute");
    let ask = "Say what the sign looks like.";
    say(Op::person(ask_goal(thread(2), range, ask, MessageKind::Instruction)));
    say(Op::agent(Kind::Report {
        message: "t0002.1".parse().expect("an id"),
        activation: 1,
        report: Report {
            outcome: ReportOutcome::Completed,
            text: "The sign is a yellow book on a pole. It is on the list of the first people.".into(),
        },
    }));
    let meeting = parsed.doc.block("place").and_then(|b| b.content.decision());
    let meeting = meeting.expect("a decision");
    let range = within(&meeting.options[1].text, "no roof").expect("the words of the option");
    let words = PartRange::of_option(meeting, PartKind::OptionText, 1, range).expect("the option");
    say(Op::person(Kind::AskPart {
        thread: thread(3),
        block: "place".into(),
        words,
        text: "Can we borrow a tent there?".into(),
        kind: MessageKind::Question,
    }));
    say(Op::agent(answer(
        3,
        "Yes, one for eight people. Twelve do not fit in it.",
    )));
    say(Op::person(Kind::Own {
        block: "hour".into(),
        text: "At three, when the shade reaches the *bandstand*".into(),
        base: None,
    }));
    parsed.print(&doc)
}

fn thread(n: u32) -> Option<ThreadId> {
    ThreadId::from_number(n)
}

fn answer(n: u32, text: &str) -> Kind {
    Kind::Answer {
        thread: thread(n).expect("a number"),
        to: None,
        text: text.into(),
    }
}

fn place(doc: &Document, block: &str, words: &str) -> Option<CharRange> {
    within(&doc.block(block)?.text(), words)
}

/// Where `words` are in `text`, in characters.
fn within(text: &str, words: &str) -> Option<CharRange> {
    let start = text[..text.find(words)?].chars().count();
    Some(CharRange {
        start,
        end: start + words.chars().count(),
    })
}

// At the root, not in a module: this is its name for `cargo test --example folio_phone`.
#[test]
fn example_prepares_a_synthetic_document() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("try/phone");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    std::fs::write(home.path().join("other.md"), "theirs").unwrap();
    let file = prepare(&dir).unwrap();
    assert_eq!(file, dir.join(FILE));

    let text = std::fs::read_to_string(&file).unwrap();
    let p = parse(&text);
    assert!(p.folio && p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    let ids: Vec<&str> = p.doc.blocks.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "goal",
            "place",
            "afternoon",
            "food",
            "bring",
            "hour",
            "invitation",
            "rain",
            "after"
        ]
    );
    let tldr = &p.doc.tldr;
    assert!(!tldr.decided.is_empty() && tldr.from_you.is_some() && tldr.risk.is_some());

    // Enough decisions to go around, one with an own answer, each with a recommendation.
    let ready = folio_core::Readiness::of(&p.doc, &Policy::standalone());
    assert_eq!(ready.waiting, ["place", "food", "invitation", "rain"]);
    assert!(ready.rewriting.is_empty() && ready.open_threads.is_empty());
    let decisions = p.doc.blocks.iter().filter_map(|b| b.content.decision());
    assert!(decisions.clone().all(|d| d.recommended.is_some()));
    let own: Vec<_> = decisions.filter_map(|d| d.own.as_deref()).collect();
    assert_eq!(own, ["At three, when the shade reaches the *bandstand*"]);

    let quotes: Vec<_> = p.doc.threads.iter().map(|t| t.anchor.quote.as_str()).collect();
    assert_eq!(quotes, ["a week before", "finds the group in a minute", "no roof"]);
    let part = p.doc.threads[2].anchor.part.as_ref().unwrap();
    assert_eq!(part.kind, PartKind::OptionText);
    let kinds: Vec<_> = p.doc.threads.iter().map(|t| t.messages[0].kind).collect();
    let (q, i) = (Some(MessageKind::Question), Some(MessageKind::Instruction));
    assert_eq!(kinds, [q, i, q]);
    assert_eq!(
        p.doc.threads.iter().map(|t| t.messages.len()).collect::<Vec<_>>(),
        [2, 1, 2]
    );
    assert!(text.contains("state.1=completed"), "{text}");

    // Nothing else there is touched, and a second time does not write over the person's work.
    let all: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(std::fs::read_to_string(dir.join("notes.txt")).unwrap(), "mine");
    assert_eq!(std::fs::read_to_string(home.path().join("other.md")).unwrap(), "theirs");
    std::fs::write(&file, "answered").unwrap();
    assert_eq!(prepare(&dir).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "answered");
    let said = instructions(&file);
    assert!(said.contains(file.to_str().unwrap()) && said.contains("folio share invite"));
}
