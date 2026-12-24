//! The files folio 0.1.0 kept next to a document move into folio's own folder: whole, once,
//! and only when no older folio uses them (SPEC §4). The time is the test's; an old window
//! and an old agent are processes that do what the test says ([`old`]).
#![cfg(unix)]

#[path = "state_migration/builds.rs"]
mod builds;
mod common;
#[path = "state_migration/old.rs"]
mod old;
#[path = "state_migration/race.rs"]
mod race;
#[path = "state_migration/unsent.rs"]
mod unsent;

use std::path::Path;

use common::{Sandbox, folio, names, sandbox};
use folio::host::picks::Said;
use folio::host::store::{self, Record, Store};
use folio::host::{self, DocFile, Event, Paths, Reader, events, picks, status};
use folio_core::markdown::parse;
use folio_core::{Kind, MessageId, Op, ThreadId};
use old::{Files, Old, ask};
use rstest::rstest;

/// Written by hand, by a person and by folio 0.1.0: what no move may touch.
const DOC: &str = "---\r
folio: 1\r
# a comment\r
title: Notes with no network\r
mood: calm\r
---\r
\r
## Goal {#goal .goal x-note=keep}\r
\r
Notes open with no network.\r
\r
q> {#t0001.1 «no network» ctx=\"with |no network| .\"}\r
q> none at all?\r
a> {#t0001.2 re=t0001.1}\r
a> None.\r
\r
## Store {#store .decision by=agent}\r
\r
Where do notes live?\r
\r
- [x] a) SQLite {rec}\r
- [ ] b) Files\r
- own:\r
\r
## Steps {#steps depends_on=store}\r
\r
1. Make a table.\r
";

/// When an older folio wrote last.
const T: i64 = 10_000;
/// When it counts as gone.
const LATER: i64 = T + 120;

fn pick(option: usize) -> Op {
    Op::person(Kind::Pick {
        block: "store".into(),
        option,
        base: None,
    })
}

fn q(thread: u32) -> MessageId {
    MessageId::new(ThreadId::from_number(thread).unwrap(), 1)
}

/// `plan.md` with a history of 0.1.0: a question, a choice the agent works on, a conflict; and
/// words the person did not send.
struct World {
    d: Sandbox,
    doc: DocFile,
    old: Files,
}

fn world() -> World {
    let d = sandbox();
    let doc = d.doc("plan.md");
    std::fs::write(&doc, DOC).unwrap();
    let old = Files::of(&doc);
    assert_eq!(old.write(ask("goal", "and at night?"), T - 5), [1]);
    assert_eq!(old.write(pick(1), T), [2]);
    let status = serde_json::json!({
        "delivered": 2,
        "acked": {"t0002.1": T - 3},
        "picks": {"store": {"event": 2, "acked": T, "work": {"blocks": ["steps"], "note": "files", "at": T}}},
        "rewrites": {"steps": ["store"]},
        "active": T,
    });
    std::fs::write(old.at("status.json"), status.to_string()).unwrap();
    for (at, text) in [("20260101T000000Z", "one"), ("20260101T000000Z-2", "two")] {
        std::fs::write(old.at(&format!("conflict-{at}.md")), text).unwrap();
    }
    std::fs::write(old.at("unfinished.json"), unsent::words(&[("goal", "  not yet…\n")])).unwrap();
    World { d, doc, old }
}

/// The six old files with their contents, by their names in folio's own folder.
fn left(old: &Files) -> Vec<(String, Vec<u8>)> {
    let dir = old.at("x").parent().unwrap().to_path_buf();
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| {
            let name = p.file_name().unwrap().to_str().unwrap();
            let name = name.strip_prefix("plan.").unwrap();
            (
                name.strip_prefix("md.").unwrap_or(name).to_string(),
                std::fs::read(&p).unwrap(),
            )
        })
        .collect();
    out.sort();
    out
}

fn restore(old: &Files, files: &[(String, Vec<u8>)]) {
    std::fs::create_dir_all(old.at("x").parent().unwrap()).unwrap();
    for (name, bytes) in files {
        std::fs::write(old.at(name), bytes).unwrap();
    }
    std::fs::write(old.lock(), "").unwrap();
}

/// Any writer comes by at `now`: that is when files move.
fn settle(doc: &DocFile, now: i64) -> Paths {
    store::lock(doc, now).unwrap().paths().clone()
}

fn moved(w: &World, was: &[(String, Vec<u8>)]) {
    for (name, bytes) in was {
        let now = std::fs::read(w.doc.state().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(now == *bytes, "{name} is not as it was");
    }
    assert_eq!(names(&w.d.path()), ["plan.md"], "only the document stays");
    assert_eq!(Record::read(&w.doc).store, Some(Store::Own));
}

fn ids(found: &[Event]) -> Vec<u64> {
    found.iter().map(|e| e.id).collect()
}

#[test]
fn everything_moves_and_the_work_goes_on() {
    let w = world();
    let (was, text) = (left(&w.old), std::fs::read(&w.doc).unwrap());
    assert_eq!(was.len(), 6);
    let paths = settle(&w.doc, LATER);
    assert!(!paths.is_adjacent());
    moved(&w, &was);
    assert!(std::fs::read(&w.doc).unwrap() == text, "the document was written");
    assert_eq!(paths.conflicts().len(), 2);
    assert_eq!(store::notes(&w.doc, LATER).unwrap(), Vec::<String>::new());

    // The question, the unfinished choice and its work are as they were.
    let s = status::of(&w.doc);
    assert_eq!((s.delivered, s.acked["t0002.1"]), (Some(2), T - 3));
    assert_eq!(s.picks["store"].work.as_ref().unwrap().blocks, ["steps"]);
    assert_eq!(ids(&Reader::stream(&w.doc, None).poll(LATER).unwrap()), [1, 2]);
    let mut on = Reader::stream(&w.doc, Some(2));
    let again = on.poll(LATER).unwrap();
    assert_eq!((ids(&again), again[0].again), (vec![2], true));
    host::apply(&w.doc, ask("steps", "how long?"), LATER).unwrap();
    assert_eq!(ids(&on.poll(LATER + 1).unwrap()), [3], "ids go on from the old log");
    let done = Said {
        complete: true,
        ..Said::default()
    };
    picks::working(&w.doc, "store", 2, &done, LATER).unwrap();
    let text = std::fs::read_to_string(&w.doc).unwrap();
    for kept in [
        "# a comment\r\n",
        "mood: calm\r\n",
        "x-note=keep",
        "a> None.\r\n",
        "«no network»",
    ] {
        assert!(text.contains(kept), "lost {kept:?}:\n{text}");
    }
}

/// What a move had copied when it was broken off, before the switch.
#[rstest]
#[case::nothing(&[])]
#[case::some(&["base", "conflict-20260101T000000Z.md"])]
#[case::everything(&["base", "status.json", "unfinished.json", "events", "conflict-20260101T000000Z.md", "conflict-20260101T000000Z-2.md"])]
fn a_move_that_was_broken_off_starts_again(#[case] copied: &[&str], #[values(false, true)] went_on: bool) {
    let w = world();
    let was = left(&w.old);
    settle(&w.doc, LATER);
    // As it was before the switch: the old files, some copies, the record not switched.
    restore(&w.old, &was);
    for (name, _) in was.iter().filter(|(n, _)| !copied.contains(&n.as_str())) {
        std::fs::remove_file(w.doc.state().join(name)).unwrap();
    }
    let record = w.doc.state().join("record.json");
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::write(&record, text.replace("\"own\"", "\"adjacent\"")).unwrap();
    assert_eq!(events::of(&w.doc).len(), 2, "the old log is the one in use");
    let mut was = was;
    if went_on {
        assert_eq!(w.old.write(ask("steps", "how long?"), LATER), [3]);
        was = left(&w.old);
    }

    settle(&w.doc, LATER + 120);
    moved(&w, &was);
    let log = events::of(&w.doc);
    assert_eq!(
        ids(&log),
        if went_on { vec![1, 2, 3] } else { vec![1, 2] },
        "twice, or lost"
    );
    assert_eq!(Paths::own(&w.doc).conflicts().len(), 2, "a conflict copy came twice");
    assert_eq!(Record::read(&w.doc).divergent, Vec::<String>::new());
}

#[test]
fn a_clean_up_that_was_broken_off_is_finished_with_no_conflict() {
    let w = world();
    let was = left(&w.old);
    settle(&w.doc, LATER);
    host::apply(&w.doc, ask("steps", "how long?"), LATER).unwrap();
    restore(&w.old, &was);
    settle(&w.doc, LATER + 1);
    assert_eq!(names(&w.d.path()), ["plan.md"]);
    assert_eq!(ids(&events::of(&w.doc)), [1, 2, 3], "the own log went back");
    assert_eq!(Record::read(&w.doc).divergent, Vec::<String>::new());
}

#[test]
fn a_copy_that_cannot_be_made_leaves_the_old_files_in_use() {
    let w = world();
    let was = left(&w.old);
    // Something stands where the copy goes.
    std::fs::create_dir_all(w.doc.state().join("events/in the way")).unwrap();
    assert!(settle(&w.doc, LATER).is_adjacent());
    let why = store::notes(&w.doc, LATER).unwrap();
    assert!(why.len() == 1 && why[0].contains("could not be copied"), "{why:?}");
    host::apply(&w.doc, ask("steps", "how long?"), LATER).unwrap();
    assert_eq!(ids(&events::of(&w.doc)), [1, 2, 3]);
    assert!(left(&w.old).len() == was.len() && w.old.lock().exists());

    std::fs::remove_dir_all(w.doc.state().join("events")).unwrap();
    let was = left(&w.old);
    settle(&w.doc, LATER + 1);
    moved(&w, &was);
}

#[test]
fn an_agent_between_two_waits_keeps_the_old_files_for_two_minutes() {
    let w = world();
    // No process and no lock: only the times say that somebody works here.
    for now in [T, T + 60, LATER - 1] {
        assert!(settle(&w.doc, now).is_adjacent(), "moved at {}", now - T);
        let why = store::notes(&w.doc, now).unwrap();
        assert!(why[0].contains("less than two minutes ago"), "{why:?}");
    }
    // What this version writes there is no sign of an older one; what the old agent writes is.
    host::apply(&w.doc, ask("steps", "how long?"), LATER - 1).unwrap();
    let old = host::Paths::adjacent(&w.doc);
    let mut s = status::read(&old);
    s.active = Some(LATER - 1);
    std::fs::write(old.status(), serde_json::to_string(&s).unwrap()).unwrap();
    assert!(settle(&w.doc, LATER + 1).is_adjacent(), "the old agent has just worked");
    assert!(settle(&w.doc, LATER + 120).is_adjacent());
    assert!(!settle(&w.doc, LATER + 121).is_adjacent());
    assert_eq!(ids(&events::of(&w.doc)), [1, 2, 3]);
}

#[test]
fn with_no_list_of_processes_the_files_stay_and_the_person_hears_why() {
    let w = world();
    let blind = w.d.home().with_processes(|| Err("no list here".into()));
    let doc = blind.doc(&w.doc).unwrap();
    assert!(settle(&doc, T + 9_000).is_adjacent());
    let why = store::notes(&doc, T + 9_000).unwrap();
    assert!(
        why[0].contains("cannot be told") && why[0].contains("no list here"),
        "{why:?}"
    );
    assert!(!settle(&w.doc, T + 9_001).is_adjacent());
}

/// SPEC §4: one log and one lock for an old window, an old agent, a new window, a new
/// command and a new agent; then the old ones end and the files move under the new ones.
#[test]
fn old_and_new_share_one_log_until_the_old_ones_end() {
    let w = world();
    let (mut window, mut agent) = (Old::start(&w.doc), Old::start(&w.doc));
    assert_eq!(agent.poll(1, T + 1), [2]);
    // Long after their last write both stand still, with no lock: they still run.
    let now = T + 5_000;
    assert!(settle(&w.doc, now).is_adjacent());
    let why = &store::notes(&w.doc, now).unwrap()[0];
    let pids = [window.pid(), agent.pid()].map(|p| format!("process {p}"));
    assert!(pids.iter().any(|p| why.contains(p)), "{why}");

    let mut reader = Reader::stream(&w.doc, Some(2));
    assert_eq!(ids(&reader.poll(now).unwrap()), [2], "the unfinished choice again");
    #[cfg(feature = "window")]
    let live = live::Live::open(&w.doc);

    // A question in the old window, the answer and a choice in the new one.
    assert_eq!(window.ask("steps", "how long?", now + 1), [3]);
    assert_eq!(ids(&reader.poll(now + 2).unwrap()), [3]);
    let answer = Kind::Answer {
        thread: q(3).thread,
        to: Some(q(3)),
        text: "a day".into(),
    };
    host::apply(&w.doc, Op::agent(answer), now + 3).unwrap();
    host::apply(&w.doc, pick(0), now + 4).unwrap();
    assert_eq!(agent.poll(3, now + 5), [4], "the old agent missed the choice");
    assert_eq!(ids(&reader.poll(now + 6).unwrap()), [4]);
    #[cfg(feature = "window")]
    live.sees("a day", Some(4));

    window.end();
    assert!(settle(&w.doc, now + 500).is_adjacent(), "the old agent still runs");
    agent.end();
    let was = left(&w.old);
    // The reader only polls, as before; the window is not opened again.
    assert_eq!(ids(&reader.poll(now + 1_000).unwrap()), Vec::<u64>::new());
    assert_eq!(names(&w.d.path()), ["plan.md"]);
    let log = was.iter().find(|(n, _)| n == "events").unwrap();
    assert!(std::fs::read(w.doc.state().join("events")).unwrap() == log.1);
    host::apply(&w.doc, ask("goal", "after the move?"), now + 1_001).unwrap();
    assert_eq!(ids(&reader.poll(now + 1_002).unwrap()), [5], "the old cursor goes on");
    #[cfg(feature = "window")]
    live.sees("after the move?", Some(4));
    assert_eq!(names(&w.d.path()), ["plan.md"], "new writes go to the own folder alone");
    assert_eq!(ids(&events::of(&w.doc)), [1, 2, 3, 4, 5]);
}

#[test]
fn an_old_window_on_a_document_with_no_files_yet_counts_too() {
    let d = sandbox();
    let doc = d.doc("plan.md");
    std::fs::write(&doc, DOC).unwrap();
    let mut window = Old::start(&doc);
    host::apply(&doc, ask("goal", "why?"), T).unwrap();
    assert_eq!(window.ask("steps", "how long?", T + 1), [2], "two logs");
    window.end();
    assert!(settle(&doc, T + 200).is_adjacent(), "nobody knows when it wrote last");
    settle(&doc, T + 320);
    assert_eq!(
        (ids(&events::of(&doc)), names(&d.path())),
        (vec![1, 2], vec!["plan.md".into()])
    );
}

/// The window that `folio review` starts looks like an old one until it says which version it is.
#[test]
fn a_document_that_has_its_own_files_keeps_them_when_a_window_starts() {
    let d = sandbox();
    let doc = d.doc("plan.md");
    std::fs::write(&doc, DOC).unwrap();
    // As the review does before it starts its window.
    settle(&doc, T);
    let window = Old::start(&doc);
    host::apply(&doc, ask("goal", "why?"), T + 1).unwrap();
    assert_eq!(names(&d.path()), ["plan.md"]);
    assert_eq!(store::notes(&doc, T + 2).unwrap(), Vec::<String>::new());
    window.end();
}

#[test]
fn a_history_an_old_folio_began_after_the_move_is_kept_beside_the_own_one() {
    let w = world();
    settle(&w.doc, LATER);
    host::apply(&w.doc, ask("steps", "how long?"), LATER).unwrap();
    let own = std::fs::read(w.doc.state().join("events")).unwrap();
    // It knows nothing of the own folder and starts a log of its own.
    let mut window = Old::start(&w.doc);
    assert_eq!(window.ask("goal", "who asks?", LATER + 1), [1]);
    let theirs = std::fs::read(w.old.at("events")).unwrap();
    assert!(!settle(&w.doc, LATER + 500).is_adjacent(), "the own files stay in use");
    let why = &store::notes(&w.doc, LATER + 500).unwrap()[0];
    assert!(why.contains(&format!("process {}", window.pid())), "{why}");
    assert!(w.old.at("events").exists(), "taken from a window that runs");
    window.end();

    settle(&w.doc, LATER + 501);
    assert_eq!(names(&w.d.path()), ["plan.md"]);
    let kept = Record::read(&w.doc).kept(&w.doc);
    assert_eq!(kept.len(), 1);
    assert!(
        std::fs::read(kept[0].join("events")).unwrap() == theirs,
        "their log is lost"
    );
    assert!(
        std::fs::read(w.doc.state().join("events")).unwrap() == own,
        "the own log changed"
    );
    let said = store::notes(&w.doc, LATER + 502).unwrap();
    assert!(
        said.len() == 1 && said[0].contains(kept[0].to_str().unwrap()),
        "{said:?}"
    );
    assert_eq!(
        store::notes(&w.doc, LATER + 503).unwrap(),
        Vec::<String>::new(),
        "said twice"
    );
    // The question itself is in the document, so the agent hears it in the own log.
    let mut r = Reader::stream(&w.doc, Some(3));
    let found = r.poll(LATER + 504).unwrap();
    let new: Vec<_> = found.iter().filter(|e| !e.again).collect();
    assert_eq!((new.len(), new[0].text.as_deref()), (1, Some("who asks?")));
}

#[test]
fn a_status_of_an_old_folio_with_no_word_of_the_agent_is_no_conflict() {
    let w = world();
    settle(&w.doc, LATER);
    std::fs::create_dir_all(w.old.at("x").parent().unwrap()).unwrap();
    std::fs::write(w.old.lock(), "").unwrap();
    let beat = format!("{{\"watcher\": {{\"since\": {LATER}, \"at\": {LATER}}}}}");
    std::fs::write(w.old.at("status.json"), beat).unwrap();
    settle(&w.doc, LATER + 200);
    assert_eq!(names(&w.d.path()), ["plan.md"]);
    assert_eq!(Record::read(&w.doc).divergent, Vec::<String>::new());
    assert_eq!(status::of(&w.doc).delivered, Some(2), "the own status is lost");
}

#[test]
fn documents_that_shared_names_each_take_their_files() {
    let w = world();
    // 0.1.0 gave `plan.txt` the same names in `.folio/`; only the locks differ.
    let other = w.d.doc("plan.txt");
    std::fs::write(&other, DOC).unwrap();
    std::fs::write(format!("{}.lock", other.display()), "").unwrap();
    let was = left(&w.old);
    settle(&w.doc, LATER);
    assert_eq!(names(&w.d.path()).len(), 9, "the other one still needs them");
    settle(&other, LATER);
    assert_eq!(names(&w.d.path()), ["plan.md", "plan.txt"]);
    let (own, shared): (Vec<_>, Vec<_>) = was.iter().partition(|(n, _)| n == "unfinished.json");
    assert!(std::fs::read(w.doc.state().join(&own[0].0)).unwrap() == own[0].1);
    assert!(!other.state().join(&own[0].0).exists(), "the words of another document");
    for (name, bytes) in shared {
        assert!(std::fs::read(other.state().join(name)).unwrap() == *bytes, "{name}");
    }
    // A new document with that stem has nothing to do with them.
    restore(&w.old, &was);
    let new = w.d.doc("plan.markdown");
    assert!(host::create(&new, "---\nfolio: 1\n---\n").unwrap());
    assert_eq!(events::of(&new), []);
}

/// The files as if nobody touched them for an hour.
fn age(dir: &Path) {
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(3_600);
    for (name, bytes) in common::tree(dir) {
        if bytes.is_some() {
            let f = std::fs::File::options().write(true).open(dir.join(name)).unwrap();
            f.set_modified(then).unwrap();
        }
    }
}

#[test]
fn the_command_says_why_the_files_stay_and_moves_them_later() {
    let w = world();
    let args = ["wait", "plan.md", "--since", "2", "--timeout", "0", "--json"];
    let r = folio(&w.d.path(), &args, None);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.err.contains("stay next to") && r.err.contains("two minutes"),
        "{}",
        r.err
    );
    let v: serde_json::Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!(
        (&v["cursor"], &v["events"][0]["id"]),
        (&2.into(), &2.into()),
        "stdout is JSON alone"
    );
    assert!(w.old.lock().exists());

    let w = world();
    age(&w.d.path());
    let r = folio(&w.d.path(), &args, None);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert_eq!(names(&w.d.path()), ["plan.md"]);
}

#[cfg(feature = "window")]
mod live {
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use folio::window::FileHost;
    use folio_ui::Host;

    use super::*;

    /// A window of this version that stays open.
    pub struct Live {
        host: FileHost,
        told: mpsc::Receiver<()>,
    }

    impl Live {
        pub fn open(doc: &DocFile) -> Live {
            let host = FileHost::new(doc);
            let (tx, told) = mpsc::channel();
            let tx = Mutex::new(tx);
            host.watch(Arc::new(move || {
                let _ = tx.lock().unwrap().send(());
            }));
            Live { host, told }
        }

        /// The window hears of changes until it shows the words, and the choice's event.
        pub fn sees(&self, words: &str, pick: Option<u64>) {
            loop {
                let s = self.host.snapshot();
                let there = s
                    .document
                    .threads
                    .iter()
                    .flat_map(|t| &t.messages)
                    .any(|m| m.text == words);
                if there && s.agent.picks.contains_key("store") == pick.is_some() && !s.agent.asked.is_empty() {
                    return;
                }
                self.told
                    .recv_timeout(Duration::from_secs(20))
                    .unwrap_or_else(|_| panic!("the window does not show «{words}»"));
            }
        }
    }
}
