//! folio ends in the middle of an act. The test ends it at a step by an error there: from then on
//! nothing of that act runs, as when the process is killed, and its lock is free.

use std::io;
use std::sync::{Arc, Mutex};

use folio::host::actions::Boundary;
use folio::host::{self, DocFile, Paths};
use folio_core::{Kind, Op};
use serde_json::{Value, json};

use crate::relay_common::{Desk, NOW, Phone, desk_watched};

/// Ends the act at each of these steps in turn; then no more.
pub type Ends = Arc<Mutex<Vec<Boundary>>>;

pub fn ending(at: &[Boundary]) -> (Desk, Ends) {
    let ends: Ends = Arc::new(Mutex::new(at.to_vec()));
    let mine = ends.clone();
    let watch = move |b: Boundary| {
        let mut left = mine.lock().unwrap();
        match left.first() == Some(&b) {
            true => {
                left.remove(0);
                Err(io::Error::other(format!("ended at {b:?}")))
            }
            false => Ok(()),
        }
    };
    (desk_watched(Arc::new(watch)), ends)
}

/// Everything folio keeps of the document but the ways and times of keeping it.
pub fn left(doc: &DocFile) -> Vec<(String, String)> {
    let p = Paths::of(doc);
    let files = [
        &*p.file,
        &p.base(),
        &p.changes(),
        &p.history(),
        &p.events(),
        &p.status(),
    ];
    let read = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_default();
    let mut all: Vec<_> = files
        .iter()
        .map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), read(p)))
        .collect();
    all.push(("copies".into(), format!("{:?}", p.conflicts().len())));
    all
}

/// Acts of every sort that writes other files, on a document of the test.
fn acts(d: &Desk, phone: &Phone, id: &str) -> Vec<(&'static str, Value)> {
    let base = |b: &str| d.version(phone, id, b);
    vec![
        ("ask", json!({ "do": "ask", "block": "goal", "text": "why?" })),
        (
            "instruct",
            json!({ "do": "ask", "block": "goal", "text": "do it", "kind": "instruction" }),
        ),
        (
            "pick",
            json!({ "do": "pick", "block": "store", "option": 1, "base": base("store") }),
        ),
        (
            "own",
            json!({ "do": "own", "block": "store", "text": "Paper", "base": base("store") }),
        ),
        (
            "edit",
            json!({ "do": "edit", "block": "goal", "text": "Keep some.", "base": base("goal") }),
        ),
    ]
}

pub const LAST: &str = "action-01";

/// The act with nobody ending it: what it must leave.
fn whole(n: usize) -> (Vec<(String, String)>, (u16, Value)) {
    let (d, _) = ending(&[]);
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let (_, op) = acts(&d, &phone, &id).remove(n);
    let r = d.act(&phone, &id, LAST, op);
    assert_eq!(r.0, 200, "{}", r.1);
    (left(&doc), r)
}

fn each_end(ends: &[Boundary]) {
    for n in 0..5 {
        let (want, answer) = whole(n);
        let (d, left_ends) = ending(ends);
        let (doc, id) = d.shared("a.md", "apple");
        let phone = d.device(&doc);
        let (name, op) = acts(&d, &phone, &id).remove(n);
        let what = format!("{name} ended at {ends:?}");
        for _ in ends {
            let (status, body) = d.act(&phone, &id, LAST, op.clone());
            assert_eq!(status, 503, "{what}: no answer came: {body}");
        }
        assert!(left_ends.lock().unwrap().is_empty(), "{what}: not reached");
        // A new process gets the same act again, much later.
        d.set_clock(NOW + 5000);
        let relay = d.again();
        assert_eq!(d.act_on(&relay, &phone, &id, LAST, op.clone()), answer, "{what}");
        assert_eq!(untimed(left(&doc)), untimed(want), "{what}");
        assert_eq!(d.act_on(&relay, &phone, &id, LAST, op), answer, "{what}");
        assert!(!doc.state().join("actions/stage").exists(), "{what}: nothing waits");
    }
}

/// An act that was not done before the end is done at the retry, with the time of that.
pub fn untimed(all: Vec<(String, String)>) -> Vec<(String, String)> {
    let later = (NOW + 5000).to_string();
    all.into_iter()
        .map(|(n, t)| (n, t.replace(&later, &NOW.to_string())))
        .collect()
}

pub fn ended_at_any_step() {
    std::thread::scope(|s| {
        for end in Boundary::ALL {
            s.spawn(move || each_end(&[end]));
        }
    });
    println!("ended at {:?}, 5 acts each", Boundary::ALL);
}

/// The step that finishes an act may end too. The retry comes in with the lock, where a
/// recovery is not watched; so the second end is at the second try of an act not done yet.
pub fn ended_twice() {
    each_end(&[Boundary::Staged, Boundary::Prepared]);
    each_end(&[Boundary::Staged, Boundary::Events]);
}

pub fn a_new_helper_goes_on() {
    for end in [Boundary::Prepared, Boundary::Document, Boundary::Events] {
        let (d, _) = ending(&[end]);
        let (doc, id) = d.shared("a.md", "apple");
        let phone = d.device(&doc);
        let ask = json!({ "do": "ask", "block": "goal", "text": "why?" });
        assert_eq!(d.act(&phone, &id, LAST, ask).0, 503);
        // It only asks what came of the act; that is enough to finish it.
        let kept = format!("/documents/{id}/actions/{LAST}");
        let (status, body) = d.call_to(&d.again(), &phone, "GET", &kept, None);
        assert_eq!(
            (status, &body["events"][0]["message"]),
            (200, &json!("t0001.1")),
            "{end:?}"
        );
        assert_eq!(host::events_since(&doc, None).0.len(), 1, "{end:?}");
    }
}

/// The window or the agent writes before the device comes back.
pub fn whoever_writes_next() {
    for end in Boundary::ALL {
        let (d, _) = ending(&[end]);
        let (doc, id) = d.shared("a.md", "apple");
        let phone = d.device(&doc);
        let ask = json!({ "do": "ask", "block": "goal", "text": "from the phone" });
        assert_eq!(d.act(&phone, &id, LAST, ask.clone()).0, 503);
        let own = Op::person(Kind::Ask {
            thread: None,
            block: "goal".into(),
            range: None,
            text: "from the window".into(),
            kind: Default::default(),
        });
        host::apply(&doc, own, NOW + 10).unwrap();
        let (status, body) = d.act(&phone, &id, LAST, ask);
        assert_eq!(status, 200, "{end:?}: {body}");
        let events = host::events_since(&doc, None).0;
        let mut texts: Vec<_> = events.iter().map(|e| e.text.clone().unwrap()).collect();
        if end != Boundary::Staged {
            assert_eq!(texts[0], "from the phone", "{end:?}: it was done before the window's");
        }
        texts.sort();
        assert_eq!(texts, ["from the phone", "from the window"], "{end:?}");
        assert_eq!(events.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2], "{end:?}");
        assert_eq!(host::document(&doc).unwrap().threads.len(), 2, "{end:?}");
        assert_eq!(Paths::of(&doc).conflicts().len(), 0, "{end:?}");
    }
}

fn by_hand(doc: &DocFile, from: &str, to: &str) {
    let text = std::fs::read_to_string(&**doc).unwrap();
    assert!(text.contains(from), "{text}");
    std::fs::write(&**doc, text.replacen(from, to, 1)).unwrap();
}

/// A plain editor takes no lock: it saves between the end and the recovery.
pub fn an_edit_by_hand_stays() {
    for end in Boundary::ALL {
        let (d, _) = ending(&[end]);
        let (doc, id) = d.shared("a.md", "apple");
        let phone = d.device(&doc);
        let op = json!({ "do": "pick", "block": "store", "option": 1, "base": d.version(&phone, &id, "store") });
        assert_eq!(d.act(&phone, &id, LAST, op.clone()).0, 503);
        by_hand(&doc, "Then the writer.", "Then the printer.");
        let (status, body) = d.act_on(&d.again(), &phone, &id, LAST, op);
        assert_eq!(status, 200, "{end:?}: {body}");
        let now = host::document(&doc).unwrap();
        assert!(now.block("steps").unwrap().text().contains("the printer"), "{end:?}");
        let store = now.block("store").unwrap().content.decision().unwrap().clone();
        assert_eq!(store.chosen, Some(1), "{end:?}");
        let picks = host::events_since(&doc, None).0;
        let picks = picks
            .iter()
            .filter(|e| e.event == host::events::EventKind::Pick)
            .count();
        assert_eq!(picks, 1, "{end:?}");
    }
}

/// The edit is of the very words the act changes. Until the document has the act, the edit wins
/// and the device hears of it; after that it is an edit of what the act left.
pub fn an_edit_of_the_same_words() {
    let mut clashes = 0;
    for end in Boundary::ALL {
        let (d, _) = ending(&[end]);
        let (doc, id) = d.shared("a.md", "apple");
        let phone = d.device(&doc);
        let op =
            json!({ "do": "edit", "block": "goal", "text": "From the phone.", "base": d.version(&phone, &id, "goal") });
        assert_eq!(d.act(&phone, &id, LAST, op.clone()).0, 503);
        let text = std::fs::read_to_string(&*doc).unwrap();
        let landed = text.contains("From the phone.");
        let old = if landed {
            "From the phone."
        } else {
            "Keep every apple in one place."
        };
        by_hand(&doc, old, "By hand.");
        let first = d.act_on(&d.again(), &phone, &id, LAST, op.clone());
        let now = host::document(&doc).unwrap();
        assert_eq!(now.block("goal").unwrap().text(), "By hand.", "{end:?}: the edit stays");
        if !landed {
            clashes += 1;
            assert_eq!(first.0, 409, "{end:?}: {}", first.1);
        }
        if end == Boundary::Prepared {
            let copies = Paths::of(&doc).conflicts();
            let copy = std::fs::read_to_string(&copies[0]).unwrap();
            assert!(
                copies.len() == 1 && copy.contains("From the phone."),
                "the act is not lost"
            );
        }
        assert_eq!(d.act(&phone, &id, LAST, op), first, "{end:?}: the answer stays");
        assert_eq!(host::document(&doc).unwrap(), now, "{end:?}");
    }
    assert!(clashes >= 2, "both the staged and the prepared act met the edit");
}

pub fn a_right_that_went() {
    let (d, _) = ending(&[Boundary::Document]);
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let ask = json!({ "do": "ask", "block": "goal", "text": "why?" });
    assert_eq!(d.act(&phone, &id, LAST, ask.clone()).0, 503);
    d.share.revoke(&phone.id(), NOW).unwrap();
    assert_eq!(d.act(&phone, &id, LAST, ask).0, 404, "it hears nothing any more");
    // What was done when it had the right is whole for the person and the agent.
    drop(host::store::lock(&doc, NOW).unwrap());
    assert_eq!(host::events_since(&doc, None).0.len(), 1);
    assert_eq!(host::document(&doc).unwrap().threads.len(), 1);
}

pub fn an_unknown_manifest() {
    let (d, _) = ending(&[Boundary::Prepared]);
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let ask = json!({ "do": "ask", "block": "goal", "text": "why?" });
    assert_eq!(d.act(&phone, &id, LAST, ask.clone()).0, 503);
    let manifest = doc.state().join("actions/stage/manifest.json");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, text.replace("\"folio_action\":1", "\"folio_action\":2")).unwrap();
    assert_eq!(d.act(&phone, &id, "action-02", ask).0, 200, "the document goes on");
    let kept = std::fs::read_dir(doc.state()).unwrap().flatten();
    let kept = kept.filter(|e| e.file_name().to_string_lossy().starts_with("unfinished-action"));
    assert_eq!(kept.count(), 1);
}
