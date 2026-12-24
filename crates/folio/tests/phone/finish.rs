//! The host's part of Done: with the decisions the device saw, a document is finished only when
//! they are the decisions it has, whatever comes between the check and the write.

use std::io;
use std::sync::{Arc, Mutex};

use folio::host::actions::Boundary;
use folio::host::{self, DocFile, Paths};
use folio_core::{Content, Kind, Op};
use serde_json::{Value, json};

use crate::relay_common::{Desk, NOW, Phone, desk, desk_watched};

/// A document with its decision made.
fn ready(d: &Desk) -> (DocFile, String, Phone) {
    let (doc, id) = d.shared("a.md", "apple");
    let text = std::fs::read_to_string(&*doc).unwrap();
    std::fs::write(&*doc, text.replace(" depends_on=store", "")).unwrap();
    let kind = Kind::Pick {
        block: "store".into(),
        option: 0,
        base: None,
    };
    host::apply(&doc, Op::person(kind), NOW).unwrap();
    let phone = d.device(&doc);
    (doc, id, phone)
}

fn done(d: &Desk, phone: &Phone, id: &str) -> Value {
    json!({ "do": "done", "decisions": { "store": d.version(phone, id, "store") } })
}

fn finished(doc: &DocFile) -> usize {
    let all = host::events_since(doc, None).0;
    all.iter().filter(|e| e.event == host::EventKind::Done).count()
}

fn add(doc: &DocFile, id: &str) {
    let text = std::fs::read_to_string(&**doc).unwrap();
    std::fs::write(
        &**doc,
        format!("{text}\n## New {{#{id} .decision}}\n\nWhich?\n\n- [x] a) One\n- [ ] b) Two\n- own:\n"),
    )
    .unwrap();
}

pub fn only_the_decisions_that_were_seen() {
    let d = desk();
    let (doc, id, phone) = ready(&d);
    let old = done(&d, &phone, &id);
    // Chosen anew, also by hand: no reason to hold, and not what was seen.
    let text = std::fs::read_to_string(&*doc).unwrap();
    std::fs::write(&*doc, text.replace("one per note", "one per day")).unwrap();
    let (status, body) = d.act(&phone, &id, "done-0001", old.clone());
    assert_eq!((status, &body["rule"]), (409, &json!("stale")), "{body}");
    assert_eq!(body["current"], d.version(&phone, &id, "store"));
    // The same act again is the same answer, though the document would take a new one.
    assert_eq!(d.act(&phone, &id, "done-0001", old), (status, body));

    let seen = done(&d, &phone, &id);
    add(&doc, "new");
    let (status, body) = d.act(&phone, &id, "done-0002", seen);
    assert_eq!((status, &body["rule"]), (409, &json!("stale")), "one more came: {body}");
    let mut more = done(&d, &phone, &id);
    more["decisions"]["new"] = d.version(&phone, &id, "new");
    more["decisions"]["gone"] = json!("0".repeat(32));
    let (status, body) = d.act(&phone, &id, "done-0003", more.clone());
    assert_eq!((status, &body["rule"]), (404, &json!("no_block")), "one went: {body}");
    assert!(!host::document(&doc).unwrap().done());
    assert_eq!(finished(&doc), 0);

    more["decisions"].as_object_mut().unwrap().remove("gone");
    let first = d.act(&phone, &id, "done-0004", more.clone());
    assert_eq!(first.0, 200, "{}", first.1);
    assert_eq!(d.act(&phone, &id, "done-0004", more), first);
    assert_eq!(finished(&doc), 1);
}

/// A device that knows nothing of it does as before.
pub fn done_with_no_decisions_is_as_before() {
    let d = desk();
    let (doc, id, phone) = ready(&d);
    assert_eq!(d.act(&phone, &id, "done-0001", json!({ "do": "done" })).0, 200);
    assert_eq!(finished(&doc), 1);
}

/// A Done that comes late, after a newer choice of the same person, does not finish that one; and
/// one that comes after another Done is no second event.
pub fn a_late_done() {
    let d = desk();
    let (doc, id, phone) = ready(&d);
    let late = done(&d, &phone, &id);
    let newer = json!({ "do": "pick", "block": "store", "option": 1, "base": d.version(&phone, &id, "store") });
    assert_eq!(d.act(&phone, &id, "pick-0001", newer).0, 200);
    let (status, body) = d.act(&phone, &id, "done-0001", late.clone());
    assert_eq!((status, &body["rule"]), (409, &json!("stale")), "{body}");
    assert!(!host::document(&doc).unwrap().done());
    let now = done(&d, &phone, &id);
    assert_eq!(d.act(&phone, &id, "done-0002", now).0, 200);
    let (status, body) = d.act(&phone, &id, "done-0003", late);
    assert_eq!((status, &body["rule"]), (422, &json!("done.already")), "{body}");
    assert_eq!(finished(&doc), 1);
}

/// A plain editor takes no lock. It saves another decision after the check: up to the moment the
/// document is written, that wins and the document stays open.
pub fn an_edit_at_the_last_moment() {
    for (at, wins) in [
        (Boundary::Staged, true),
        (Boundary::Prepared, true),
        (Boundary::Document, false),
    ] {
        let edit: Arc<Mutex<Option<DocFile>>> = Arc::default();
        let mine = edit.clone();
        let d = desk_watched(Arc::new(move |b| {
            if b == at
                && let Some(doc) = mine.lock().unwrap().take()
            {
                let text = std::fs::read_to_string(&*doc)?;
                let other = text.replace("one per note", "one per day");
                if other == text {
                    return Err(io::Error::other("the words are not there"));
                }
                std::fs::write(&*doc, other)?;
            }
            Ok(())
        }));
        let (doc, id, phone) = ready(&d);
        let op = done(&d, &phone, &id);
        *edit.lock().unwrap() = Some(doc.clone());
        let first = d.act(&phone, &id, "done-0001", op.clone());
        let now = host::document(&doc).unwrap();
        let text = std::fs::read_to_string(&*doc).unwrap();
        assert!(text.contains("one per day"), "{at:?}: the edit stays");
        assert_eq!(now.done(), !wins, "{at:?}: {}", first.1);
        assert_eq!(first.0, if wins { 409 } else { 200 }, "{at:?}: {}", first.1);
        assert_eq!(finished(&doc), usize::from(!wins), "{at:?}");
        assert_eq!(
            Paths::of(&doc).conflicts().len(),
            0,
            "{at:?}: nothing of theirs to keep"
        );
        // Later, and after a new start of folio, it is still that answer.
        assert_eq!(d.act_on(&d.again(), &phone, &id, "done-0001", op), first, "{at:?}");
        assert_eq!(finished(&doc), usize::from(!wins), "{at:?}");
        if wins {
            assert_eq!(d.act(&phone, &id, "done-0002", done(&d, &phone, &id)).0, 200);
            assert_eq!(finished(&doc), 1);
        }
    }
}

/// An edit of a text at that moment is merged, as with any act.
pub fn an_edit_of_a_text_does_not_stop_it() {
    let edit: Arc<Mutex<Option<DocFile>>> = Arc::default();
    let mine = edit.clone();
    let d = desk_watched(Arc::new(move |b| {
        if b == Boundary::Prepared
            && let Some(doc) = mine.lock().unwrap().take()
        {
            let text = std::fs::read_to_string(&*doc)?;
            std::fs::write(&*doc, text.replace("Then the writer.", "Then the printer."))?;
        }
        Ok(())
    }));
    let (doc, id, phone) = ready(&d);
    let op = done(&d, &phone, &id);
    *edit.lock().unwrap() = Some(doc.clone());
    assert_eq!(d.act(&phone, &id, "done-0001", op).0, 200);
    let now = host::document(&doc).unwrap();
    assert!(now.done());
    let Content::Text { text } = &now.block("steps").unwrap().content else {
        panic!("a text");
    };
    assert!(text.contains("the printer"));
}
