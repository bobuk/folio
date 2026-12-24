//! `folio remove`: what it takes out, and what it refuses with nothing written.

use super::*;

fn refused(p: &Plan, block: &str, base: &str, code: i32, why: &str) {
    let (text, changes) = (p.text(), p.changes());
    let r = p.try_run(&["remove", "plan.md", block, "--base", base]);
    assert_eq!((r.code, r.out.as_str()), (code, ""), "{}", r.err);
    assert!(r.err.contains(why), "{:?} does not say {why:?}", r.err);
    assert_eq!((p.text(), p.changes()), (text, changes));
}

#[test]
fn a_block_goes_with_its_heading_and_every_other_byte_stays() {
    let p = Plan::new(PLAN);
    let r = p.run(&["remove", "plan.md", "later", "--base", &p.version("later")]);
    assert_eq!(r.out, "removed later\n");
    assert_eq!(p.text(), PLAN.replace("## Later {#later}\n\nThink about search.\n", ""));
}

#[test]
fn a_block_read_before_it_changed_stays() {
    let p = Plan::new(PLAN);
    let base = p.version("later");
    p.edit("later", "Mine.");
    refused(&p, "later", &base, 5, "moved on");
    refused(&p, "nothing", &base, 3, "nothing");
    refused(&p, "later", "v1", 2, "content version");
}

#[test]
fn a_block_with_a_thread_or_a_dependent_stays() {
    let p = Plan::new(PLAN);
    refused(&p, "store", &p.version("store"), 4, "depends on store");
    p.run(&["ask", "plan.md", "later", "Why?"]);
    refused(&p, "later", &p.version("later"), 4, "t0001");
    p.run(&["close", "plan.md", "t0001"]);
    refused(&p, "later", &p.version("later"), 4, "t0001");
}

#[test]
fn what_an_editor_added_since_folio_wrote_keeps_the_block_too() {
    let written = || {
        let p = Plan::new(PLAN);
        p.revise("goal", "Keep all notes.");
        p
    };
    let p = written();
    p.by_hand("Think about search.\n", "Think about search.\n\nq> Why later?\n");
    refused(&p, "later", &p.version("later"), 4, "its discussion would be lost");
    let p = written();
    p.by_hand("{#goal .wide", "{#goal .wide depends_on=later");
    refused(&p, "later", &p.version("later"), 4, "block goal depends on later");
    let p = written();
    let base = p.version("later");
    p.by_hand("Think about search.", "Think about search, by hand.");
    refused(&p, "later", &base, 5, "moved on");
    // An edit by hand of another block stays, and is not a change of the agent.
    p.by_hand("then the writer", "then a writer");
    p.run(&["remove", "plan.md", "later", "--base", &p.version("later")]);
    assert!(p.text().contains("then a writer"));
    assert_eq!(
        p.kinds(),
        [("goal".to_string(), Changed), ("later".to_string(), Removed)]
    );
}

#[test]
fn the_agent_does_not_remove_what_the_person_decided() {
    let p = Plan::new(&PLAN.replace(" depends_on=store", ""));
    p.run(&["--as", "person", "pick", "plan.md", "store", "b"]);
    refused(&p, "store", &p.version("store"), 4, "the person decided this");
    p.run(&[
        "--as",
        "person",
        "remove",
        "plan.md",
        "store",
        "--base",
        &p.version("store"),
    ]);
    assert!(p.document().block("store").is_none() && p.changes().is_empty());
}

#[test]
fn a_done_document_keeps_its_blocks() {
    let p = Plan::new(PLAN);
    p.run(&["done", "plan.md"]);
    let text = p.text();
    let r = p.try_run(&["remove", "plan.md", "later", "--base", &p.version("later")]);
    assert_eq!((r.code, p.text()), (4, text), "{}", r.err);
}

/// The words of a thread went by hand to another block: the thread is there now, whatever block
/// the file still says (SPEC §2).
#[test]
fn a_thread_holds_the_block_its_words_are_in_now() {
    let words = "Look for a note by any word in it, also by a part of the word.";
    let asked = || {
        let p = Plan::new(PLAN);
        p.by_hand("Think about search.", &format!("Think about search.\n\n{words}"));
        p.run(&["ask", "plan.md", "later", "--quote", "by any word", "Why?"]);
        p
    };
    // Out of the block: it can go, and the thread stays with its words.
    let p = asked();
    p.by_hand(&format!("\n\n{words}"), "");
    p.by_hand("in one place.", &format!("in one place.\n\n{words}"));
    p.run(&["remove", "plan.md", "later", "--base", &p.version("later")]);
    let d = p.document();
    assert!(d.block("later").is_none());
    assert_eq!(
        (d.threads[0].block(), d.threads[0].anchor.quote.as_str()),
        ("goal", "by any word")
    );
    assert_eq!(p.kinds(), [("later".to_string(), Removed)]);
    // Into it: it stays.
    let p = asked();
    p.by_hand(&format!("\n\n{words}"), "");
    p.by_hand("then the writer.", &format!("then the writer.\n\n{words}"));
    refused(&p, "steps", &p.version("steps"), 4, "t0001");
}
