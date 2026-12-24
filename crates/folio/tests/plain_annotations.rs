//! What is said about ordinary Markdown is kept beside it (SPEC §4), from the first thing said, for
//! the window and every command alike. The text changes only by a program that is not folio, and
//! then the threads find their words again or say that they cannot.

mod common;

use std::path::{Path, PathBuf};

use common::{Run, Sandbox, folio, names, sandbox, tree};
use folio::host::{self, DocFile, HostError};
use folio_core::{Kind, MessageKind, Op};
use rstest::rstest;
use serde_json::{Value, json};

const DOC: &str = "# Plan\n\nBuy cheap things.\n\n# Later\n\nSell them again.\n";
const NOTES: &str = ".folio/plan.md.annotations.json";

fn setup() -> Sandbox {
    let d = sandbox();
    std::fs::write(d.path().join("plan.md"), DOC).unwrap();
    d
}

fn ok(d: &Sandbox, args: &[&str]) -> Run {
    let r = folio(&d.path(), args, None);
    assert_eq!(r.code, 0, "{args:?}: {}", r.err);
    r
}

fn json_of(d: &Sandbox, args: &[&str]) -> Value {
    let r = ok(d, args);
    serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("{e}: {}", r.out))
}

fn show(d: &Sandbox) -> Value {
    json_of(d, &["show", "plan.md", "--json"])
}

fn text(d: &Sandbox, name: &str) -> String {
    std::fs::read_to_string(d.path().join(name)).unwrap()
}

fn question(block: &str, text: &str) -> Op {
    Op::person(Kind::Ask {
        thread: None,
        block: block.into(),
        range: None,
        text: text.into(),
        kind: MessageKind::Question,
    })
}

#[test]
fn the_first_thing_said_makes_one_file_beside_the_document() {
    let d = setup();
    ok(&d, &["pending", "plan.md"]);
    assert_eq!(names(&d.path()), ["plan.md"]);
    ok(&d, &["ask", "plan.md", "plan", "--quote", "cheap", "How cheap?"]);
    assert_eq!(names(&d.path()), [".folio", NOTES, "plan.md"]);
    assert_eq!(text(&d, "plan.md"), DOC);
    let kept: Value = serde_json::from_str(&text(&d, NOTES)).unwrap();
    assert_eq!(
        (&kept["folio_annotations"], &kept["file"]),
        (&json!(1), &json!("plan.md"))
    );
    assert_eq!(show(&d)["ordinary"]["annotations"], json!(d.path().join(NOTES)));
}

#[test]
fn files_that_differ_only_in_the_extension_are_apart() {
    let d = setup();
    std::fs::write(d.path().join("plan.markdown"), DOC).unwrap();
    ok(&d, &["ask", "plan.md", "plan", "one"]);
    ok(&d, &["ask", "plan.markdown", "later", "two"]);
    ok(&d, &["answer", "plan.md", "--to", "t0001.1", "yes"]);
    assert_eq!(json_of(&d, &["pending", "plan.md", "--json"]), json!([]));
    let other = json_of(&d, &["pending", "plan.markdown", "--json"]);
    assert_eq!(other[0]["text"], "two");
    let kept: Vec<String> = names(&d.path())
        .into_iter()
        .filter(|n| n.starts_with(".folio/"))
        .collect();
    assert_eq!(kept, [".folio/plan.markdown.annotations.json", NOTES]);
}

#[test]
fn an_op_that_says_nothing_new_writes_nothing() {
    let d = setup();
    ok(&d, &["ask", "plan.md", "plan", "why?"]);
    ok(&d, &["answer", "plan.md", "--to", "t0001.1", "because"]);
    let before = tree(&d.path());
    let r = ok(&d, &["answer", "plan.md", "--to", "t0001.1", "because"]);
    assert_eq!(r.out, "", "the same answer again is no message");
    assert_eq!(tree(&d.path()), before);
    let messages = show(&d)["document"]["threads"][0]["messages"].clone();
    assert_eq!(messages.as_array().unwrap().len(), 2);
}

#[test]
fn reading_the_events_again_gives_the_same_ones_and_a_cursor_gives_no_old_one() {
    let d = setup();
    ok(&d, &["ask", "plan.md", "plan", "one"]);
    ok(&d, &["ask", "plan.md", "later", "two"]);
    let wait = |since: &str| {
        let args = ["wait", "plan.md", "--since", since, "--timeout", "0", "--json"];
        json_of(&d, &args)
    };
    let all = wait("0");
    assert_eq!(all["events"].as_array().unwrap().len(), 2);
    assert_eq!(wait("0"), all, "a replay");
    assert_eq!(wait("1")["events"], json!([all["events"][1]]));
    assert_eq!(wait("2")["events"], json!([]));
    ok(&d, &["answer", "plan.md", "--to", "t0001.1", "yes"]);
    ok(&d, &["answer", "plan.md", "--to", "t0001.1", "yes"]);
    assert_eq!(wait("2"), json!({"cursor": 2, "events": []}), "an answer is no event");
    ok(&d, &["reply", "plan.md", "--to", "t0001", "and then?"]);
    let next = wait("2");
    assert_eq!(next["events"][0]["message"], "t0001.3");
    assert_eq!(next["cursor"], 3);
}

#[test]
fn writers_at_the_same_time_lose_nothing() {
    let d = setup();
    let file = d.doc("plan.md");
    std::thread::scope(|s| {
        for i in 0..8 {
            let file = &file;
            s.spawn(move || host::apply(file, question("plan", &format!("question {i}")), 1).unwrap());
        }
    });
    let doc = host::read(&file).unwrap().doc;
    assert_eq!(doc.threads.len(), 8);
    let (events, cursor) = host::events_since(&file, Some(0));
    assert_eq!((events.len(), cursor), (8, 8), "one event for each question");
    assert_eq!(text(&d, "plan.md"), DOC);
}

#[test]
fn a_consent_to_a_list_that_reads_another_way_now_is_refused() {
    let d = setup();
    // The person reads a list, another program changes it, then they agree.
    let list = "# Fruit\n\n- [ ] apples\n- [ ] pears\n";
    std::fs::write(d.path().join("list.md"), list).unwrap();
    let file = d.doc("list.md");
    let seen = host::annotations::checklists(&file).unwrap().remove(0);
    std::fs::write(&file, list.replace("pears", "plums")).unwrap();
    let err = host::annotations::agree(&file, &seen, Some(1)).unwrap_err();
    assert_eq!(err.exit_code(), 5, "{err}");
    assert!(!host::annotations::path(&file).exists());
}

#[test]
fn a_closed_thread_opens_again_and_nothing_of_it_is_lost() {
    let d = setup();
    ok(&d, &["ask", "plan.md", "plan", "why?"]);
    ok(&d, &["answer", "plan.md", "--to", "t0001.1", "because"]);
    let state = || show(&d)["document"]["threads"][0]["state"].clone();
    ok(&d, &["close", "plan.md", "t0001"]);
    assert_eq!(state(), "closed");
    ok(&d, &["reopen", "plan.md", "t0001"]);
    assert_eq!(state(), "open");
    let messages = show(&d)["document"]["threads"][0]["messages"].clone();
    assert_eq!(messages.as_array().unwrap().len(), 2);
    ok(&d, &["done", "plan.md"]);
    assert_eq!(show(&d)["document"]["meta"]["state"], "done");
    assert_eq!(folio(&d.path(), &["ask", "plan.md", "plan", "more"], None).code, 4);
    ok(&d, &["reopen", "plan.md"]);
    ok(&d, &["ask", "plan.md", "plan", "more"]);
    assert_eq!(text(&d, "plan.md"), DOC);
}

#[test]
fn review_has_the_events_and_the_result_of_the_same_document() {
    let d = setup();
    ok(&d, &["ask", "plan.md", "plan", "why?"]);
    ok(&d, &["answer", "plan.md", "--to", "t0001.1", "because"]);
    ok(&d, &["done", "plan.md"]);
    let r = ok(&d, &["review", "plan.md", "--no-window", "--json", "--resume", "0"]);
    let lines: Vec<Value> = r.out.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let events: Vec<&str> = lines.iter().filter_map(|l| l["event"].as_str()).collect();
    assert_eq!(events.iter().filter(|e| **e == "done").count(), 1, "{}", r.out);
    assert_eq!(lines.last().unwrap()["event"], "result", "{}", r.out);
    assert_eq!(text(&d, "plan.md"), DOC);
}

#[test]
fn a_file_made_folio_says_where_its_annotations_stay() {
    let d = setup();
    ok(&d, &["ask", "plan.md", "plan", "why?"]);
    let kept = text(&d, NOTES);
    let r = ok(&d, &["fmt", "plan.md"]);
    assert!(r.err.contains("plan.md.annotations.json"), "{}", r.err);
    assert_eq!(text(&d, NOTES), kept);
    assert_eq!(show(&d)["document"]["threads"], json!([]));
}

/// How the thread of [`DOC`] on «cheap» stands after an edit of the file.
fn after_edit(edited: &str) -> (Sandbox, Value) {
    let d = setup();
    ok(&d, &["ask", "plan.md", "plan", "--quote", "cheap", "How cheap?"]);
    ok(&d, &["answer", "plan.md", "--to", "t0001.1", "very"]);
    ok(&d, &["reply", "plan.md", "--to", "t0001", "How very?"]);
    std::fs::write(d.path().join("plan.md"), edited).unwrap();
    let pending = json_of(&d, &["pending", "plan.md", "--json"]);
    assert_eq!(text(&d, "plan.md"), edited, "only the editor writes the text");
    let anchor = pending[0]["anchor"].clone();
    (d, anchor)
}

#[rstest]
#[case::words_before_it("# Plan\n\nToday we go out. Buy cheap things.\n\n# Later\n\nSell them again.\n")]
#[case::a_block_before_it("# First\n\nNew.\n\n# Plan\n\nBuy cheap things.\n\n# Later\n\nSell them again.\n")]
#[case::the_same_word_with_other_words_around_it(
    "# Plan\n\nBuy cheap things. No cheap shoes.\n\n# Later\n\nSell them again.\n"
)]
fn a_thread_finds_its_words_after_an_edit(#[case] edited: &str) {
    let (_d, anchor) = after_edit(edited);
    assert_eq!(anchor["state"], "resolved", "{anchor}");
    let start = anchor["start"].as_u64().unwrap() as usize;
    let block = edited.split("# Plan\n\n").nth(1).unwrap();
    let found: String = block.chars().skip(start).take(5).collect();
    assert_eq!(found, "cheap");
    let before: String = block.chars().take(start).collect();
    assert!(before.ends_with("Buy "), "the word it was on, not the other one");
}

#[rstest]
#[case::missing("# Plan\n\nBuy things.\n\n# Later\n\nSell them again.\n", "orphaned")]
#[case::ambiguous(
    "# Plan\n\nBuy cheap things. Buy cheap things.\n\n# Later\n\nSell them again.\n",
    "ambiguous"
)]
fn a_thread_with_no_certain_place_says_so_and_keeps_its_words(#[case] edited: &str, #[case] state: &str) {
    let (d, anchor) = after_edit(edited);
    assert_eq!(anchor["state"], state);
    let messages = show(&d)["document"]["threads"][0]["messages"].clone();
    assert_eq!(messages.as_array().unwrap().len(), 3);
    // It goes on all the same, and finds its place when the words come back.
    ok(&d, &["answer", "plan.md", "--to", "t0001.3", "so"]);
    std::fs::write(d.path().join("plan.md"), DOC).unwrap();
    ok(&d, &["reply", "plan.md", "--to", "t0001", "again"]);
    let pending = json_of(&d, &["pending", "plan.md", "--json"]);
    assert_eq!(pending[0]["anchor"]["state"], "resolved");
}

#[test]
fn a_thread_of_a_section_that_is_gone_stands_apart() {
    let d = setup();
    ok(&d, &["ask", "plan.md", "later", "When?"]);
    ok(&d, &["close", "plan.md", "t0001"]);
    std::fs::write(d.path().join("plan.md"), "# Plan\n\nBuy cheap things.\n").unwrap();
    let r = ok(&d, &["show", "plan.md"]);
    let (_, gone) = r
        .out
        .split_once("## not in the text any more")
        .expect("a part of its own");
    assert!(gone.contains("When?"), "{}", r.out);
    // A write about something else keeps it.
    ok(&d, &["ask", "plan.md", "plan", "why?"]);
    assert_eq!(show(&d)["document"]["threads"].as_array().unwrap().len(), 2);
}

#[test]
fn what_cannot_be_written_is_an_error_and_not_said() {
    let d = setup();
    // Where the folder must be is a file.
    std::fs::write(d.path().join(".folio"), "mine").unwrap();
    let before = tree(&d.path());
    let r = folio(&d.path(), &["ask", "plan.md", "plan", "why?"], None);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(r.err.contains("nothing is saved"), "{}", r.err);
    assert_eq!(tree(&d.path()), before);
    assert_eq!(show(&d)["document"]["threads"], json!([]));
    let events = json_of(&d, &["wait", "plan.md", "--since", "0", "--timeout", "0", "--json"]);
    assert_eq!(
        events["events"],
        json!([]),
        "the agent hears of nothing that is not kept"
    );
}

#[rstest]
#[case::of_a_newer_folio(r#"{"folio_annotations": 2, "file": "plan.md", "threads": []}"#)]
#[case::of_another_program(r#"{"notes": []}"#)]
#[case::broken("{\"folio_annotations\": 1,")]
fn annotations_that_do_not_read_are_never_written_over(#[case] kept: &str) {
    let d = setup();
    std::fs::create_dir(d.path().join(".folio")).unwrap();
    std::fs::write(d.path().join(NOTES), kept).unwrap();
    for args in [&["ask", "plan.md", "plan", "why?"][..], &["show", "plan.md"]] {
        let r = folio(&d.path(), args, None);
        assert_ne!(r.code, 0);
        assert!(r.err.contains("annotations.json"), "{}", r.err);
    }
    assert_eq!(text(&d, NOTES), kept);
}

#[cfg(unix)]
#[test]
fn a_link_and_its_file_are_one_document() {
    let d = setup();
    std::fs::create_dir(d.path().join("links")).unwrap();
    std::os::unix::fs::symlink("../plan.md", d.path().join("links/mine.md")).unwrap();
    ok(&d, &["ask", "links/mine.md", "plan", "why?"]);
    assert!(d.path().join(NOTES).exists());
    assert_eq!(names(&d.path().join("links")), ["mine.md"]);
    assert_eq!(json_of(&d, &["pending", "plan.md", "--json"])[0]["text"], "why?");
}

#[test]
fn a_host_refuses_words_for_the_text() {
    let d = setup();
    let file: DocFile = d.doc("plan.md");
    let op = Op::agent(Kind::Remove {
        block: "later".into(),
        base: host::read(&file).unwrap().doc.block("later").unwrap().content_version(),
    });
    let err = host::apply(&file, op, 1).unwrap_err();
    assert!(matches!(err, HostError::Refused(_)), "{err}");
    assert_eq!(
        host::annotations::path(Path::new("/a/b.md")),
        PathBuf::from("/a/.folio/b.md.annotations.json")
    );
}

#[cfg(feature = "window")]
mod window {
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    use folio::window::FileHost;
    use folio_ui::Host;
    use rune::Key;

    use super::common::window::Win;
    use super::*;

    const SIZE: (f32, f32) = (1100.0, 1200.0);

    fn open(d: &Sandbox) -> Win {
        Win::of_file(&d.doc("plan.md"), SIZE)
    }

    #[test]
    fn a_question_on_selected_words_goes_to_the_agent_and_its_answer_comes_back() {
        let d = setup();
        let mut w = open(&d);
        w.select("block-plan", "cheap", "cheap");
        w.key(Key::Tab, false);
        w.type_text("How cheap?");
        w.key(Key::Enter, true);
        assert!(!w.has("page-error"));
        // The agent.
        let v = json_of(&d, &["wait", "plan.md", "--json", "--timeout", "0"]);
        let event = &v["events"][0];
        assert_eq!(
            (&event["text"], &event["quote"]),
            (&json!("How cheap?"), &json!("cheap"))
        );
        let to = event["message"].as_str().unwrap();
        ok(&d, &["answer", "plan.md", "--to", to, "Under ten."]);
        // The window that opens next.
        drop(w);
        let w = open(&d);
        assert!(w.says("thread-t0001").contains("Under ten."));
        drop(w);
        ok(&d, &["close", "plan.md", "t0001"]);
        let w = open(&d);
        assert!(!w.says("page").contains("Under ten."));
        assert!(w.has("closed-count-plan"));
        drop(w);
        ok(&d, &["reopen", "plan.md", "t0001"]);
        let w = open(&d);
        assert!(w.says("thread-t0001").contains("Under ten."));
        assert_eq!(text(&d, "plan.md"), DOC);
    }

    #[test]
    fn a_window_that_cannot_save_a_question_says_so_and_keeps_the_words() {
        let d = setup();
        std::fs::write(d.path().join(".folio"), "mine").unwrap();
        let mut w = open(&d);
        w.press("ask-plan");
        w.type_text("why?");
        w.key(Key::Enter, true);
        assert!(w.says("page-error").contains("nothing is saved"), "{}", w.says("head"));
        assert!(!w.has("thread-t0001"));
        assert!(w.has("ask-field"));
    }

    #[test]
    fn the_name_of_the_file_is_the_title_of_a_document_with_none() {
        let d = setup();
        assert!(open(&d).says("head").contains("plan.md"));
        assert_eq!(show(&d)["document"]["meta"]["title"], json!(null));
    }

    #[test]
    fn a_word_of_the_agent_and_an_edit_wake_the_window() {
        let d = setup();
        let h = FileHost::new(&d.doc("plan.md"));
        let (tx, rx) = mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        h.watch(Arc::new(move || {
            let _ = tx.lock().unwrap().send(());
        }));
        let woken = || rx.recv_timeout(Duration::from_secs(20)).expect("the window is told");
        ok(&d, &["ask", "plan.md", "plan", "why?"]);
        woken();
        assert_eq!(h.snapshot().document.threads.len(), 1);
        // What came together with the first word is not the next one.
        while rx.recv_timeout(Duration::from_millis(700)).is_ok() {}
        std::fs::write(d.path().join("plan.md"), format!("{DOC}\nMore.\n")).unwrap();
        woken();
        let blocks = h.snapshot().document.blocks;
        assert!(blocks.last().unwrap().text().ends_with("More."));
    }

    #[test]
    fn the_discussion_of_a_gone_section_is_at_the_end_of_the_page() {
        let d = setup();
        ok(&d, &["ask", "plan.md", "later", "When?"]);
        ok(&d, &["close", "plan.md", "t0001"]);
        std::fs::write(d.path().join("plan.md"), "# Plan\n\nBuy cheap things.\n").unwrap();
        let w = open(&d);
        assert!(w.has("lost") && w.has("thread-t0001"));
    }
}
