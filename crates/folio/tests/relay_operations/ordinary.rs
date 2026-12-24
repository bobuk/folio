//! Ordinary Markdown (SPEC §3.1) under the window and under a device: folio writes only what is
//! said about it, beside it.

use folio::host::{annotations, document};
use serde_json::json;

use super::twins::{Twins, twins};
use crate::relay_common::NOW;

const TEXT: &str = "# Goal\n\nKeep every note.\n\n# Store\n\n- [ ] SQLite\n- [ ] Files\n";

fn ordinary() -> Twins {
    twins(|doc| std::fs::write(&**doc, TEXT).unwrap())
}

fn untouched(t: &Twins) {
    for f in &t.files {
        assert_eq!(std::fs::read_to_string(&**f).unwrap(), TEXT, "its text is not folio's");
    }
}

pub fn asked_never_written() {
    let mut t = ordinary();
    let mut w = t.window();
    let seen = t.d.get(&t.phone, &format!("/documents/{}", t.id)).1;
    assert_eq!(seen["text_edits"], false);
    w.rt.update(|s, tx| {
        s.ask_block("goal", tx);
        *s.field(None) = rune::TextEdit::new("Every one?");
        s.send_ask();
    });
    w.rest();
    let done = t.done(json!({ "do": "ask", "block": "goal", "text": "Every one?" }));
    assert_eq!(done["events"][0]["event"], "question");
    t.same(&w);
    assert_eq!(document(&t.files[1]).unwrap().threads.len(), 1);
    // A device that waits hears of it: only the file beside the document has changed.
    let after = json!({ "after": seen["version"], "wait": 0 });
    let path = format!("/documents/{}/changes", t.id);
    let new = t.d.call(&t.phone, "GET", &path, Some(after)).1;
    assert_eq!(new["pending"], json!(["t0001.1"]));
    // The window opens no editor on the text, and a device writes none either.
    let base = t.base("goal");
    t.refused(
        json!({ "do": "edit", "block": "goal", "text": "Other.", "base": base }),
        422,
        "refused",
    );
    t.done(json!({ "do": "done" }));
    assert!(document(&t.files[1]).unwrap().done());
    untouched(&t);
}

pub fn a_list_made_a_decision() {
    let mut t = ordinary();
    t.both(|doc| {
        let list = annotations::checklists(doc).unwrap().remove(0);
        annotations::agree_at(doc, &list, None, NOW).unwrap();
    });
    let doc = document(&t.files[0]).unwrap();
    let block = doc
        .blocks
        .iter()
        .find(|b| b.content.decision().is_some())
        .unwrap()
        .id
        .clone();
    let mut w = t.window();
    w.rt.update(|s, _| s.pick(&block, 1));
    w.rest();
    let base = t.base(&block);
    let done = t.done(json!({ "do": "pick", "block": block, "option": 1, "base": base }));
    assert_eq!(done["events"][0]["event"], "pick");
    t.same(&w);
    let doc = document(&t.files[1]).unwrap();
    assert_eq!(doc.block(&block).unwrap().content.decision().unwrap().chosen, Some(1));
    untouched(&t);
}

pub fn no_title() {
    let t = ordinary();
    let w = t.window();
    assert_eq!(w.rt.state.snap.document.meta.title.as_deref(), Some("plan.md"));
    for path in ["/documents".to_string(), format!("/documents/{}", t.id)] {
        let (status, seen) = t.d.get(&t.phone, &path);
        assert_eq!(status, 200);
        assert!(!seen.to_string().contains("plan.md"), "{seen}");
    }
}

pub fn annotations_that_do_not_read() {
    let mut t = ordinary();
    let beside = annotations::path(&t.files[1]);
    std::fs::create_dir_all(beside.parent().unwrap()).unwrap();
    let newer = r#"{ "folio_annotations": 9 }"#;
    std::fs::write(&beside, newer).unwrap();
    let ask = json!({ "do": "ask", "block": "goal", "text": "Every one?" });
    let said = t.refused(ask.clone(), 503, "unreadable");
    assert!(!said.to_string().contains("plan"), "{said}");
    assert_eq!(std::fs::read_to_string(&beside).unwrap(), newer);
    let (status, _) = t.d.get(&t.phone, &format!("/documents/{}", t.id));
    assert_eq!(status, 503);
    // It was not kept as an answer: the same act goes through once the file is away.
    std::fs::remove_file(&beside).unwrap();
    assert_eq!(t.d.act(&t.phone, &t.id, "action-01", ask).0, 200);
}
