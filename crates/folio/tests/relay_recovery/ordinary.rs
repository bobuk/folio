//! The same for ordinary Markdown: the act goes into the annotations beside it, and its text is
//! never written.

use folio::host::actions::Boundary;
use folio::host::{self, DocFile, annotations};
use serde_json::{Value, json};

use super::crash::{LAST, ending, left, untimed};
use crate::relay_common::{Desk, NOW, Phone};

const TEXT: &str = "# Goal\n\nKeep every note.\n\n# Steps\n\nWrite it.\n";

fn shared(d: &Desk) -> (DocFile, String, Phone) {
    let doc = d.file("a.md", "apple");
    std::fs::write(&*doc, TEXT).unwrap();
    let id = d.share.enable(&doc, NOW).unwrap().id;
    let phone = d.device(&doc);
    // Something is said already: the act must not lose it.
    let first = json!({ "do": "ask", "block": "steps", "text": "who?" });
    assert_eq!(d.act(&phone, &id, "action-00", first).0, 200);
    (doc, id, phone)
}

fn ask() -> Value {
    json!({ "do": "ask", "block": "goal", "text": "why?" })
}

fn said(doc: &DocFile) -> String {
    std::fs::read_to_string(annotations::path(doc)).unwrap()
}

pub fn ended_at_any_step() {
    let whole = {
        let (d, _) = ending(&[]);
        let (doc, id, phone) = shared(&d);
        let answer = d.act(&phone, &id, LAST, ask());
        assert_eq!(answer.0, 200, "{}", answer.1);
        (untimed(left(&doc)), said(&doc), answer)
    };
    for end in Boundary::ALL {
        let (d, ends) = ending(&[]);
        let (doc, id, phone) = shared(&d);
        ends.lock().unwrap().push(end);
        assert_eq!(d.act(&phone, &id, LAST, ask()).0, 503, "{end:?}");
        assert!(ends.lock().unwrap().is_empty(), "{end:?}: not reached");
        d.set_clock(NOW + 5000);
        let relay = d.again();
        let answer = d.act_on(&relay, &phone, &id, LAST, ask());
        assert_eq!((untimed(left(&doc)), said(&doc), answer), whole, "{end:?}");
        assert_eq!(d.act_on(&relay, &phone, &id, LAST, ask()), whole.2, "{end:?}");
        assert_eq!(host::events_since(&doc, None).0.len(), 2, "{end:?}");
        assert_eq!(std::fs::read_to_string(&*doc).unwrap(), TEXT, "{end:?}");
        assert!(!doc.state().join("actions/stage").exists(), "{end:?}: nothing waits");
    }
}

pub fn an_edit_by_hand_stays() {
    for end in Boundary::ALL {
        let (d, ends) = ending(&[]);
        let (doc, id, phone) = shared(&d);
        ends.lock().unwrap().push(end);
        assert_eq!(d.act(&phone, &id, LAST, ask()).0, 503, "{end:?}");
        let edited = format!("A new beginning.\n\n{TEXT}The end.\n");
        std::fs::write(&*doc, &edited).unwrap();
        let (status, body) = d.act_on(&d.again(), &phone, &id, LAST, ask());
        assert_eq!(status, 200, "{end:?}: {body}");
        assert_eq!(std::fs::read_to_string(&*doc).unwrap(), edited, "{end:?}");
        assert_eq!(host::document(&doc).unwrap().threads.len(), 2, "{end:?}");
        assert_eq!(host::events_since(&doc, None).0.len(), 2, "{end:?}");
    }
}

/// As when a checkout brings the annotations of another branch: they stay, the device hears that
/// its act has no place, and what it said is kept aside.
pub fn other_annotations_stay() {
    let (d, ends) = ending(&[]);
    let (doc, id, phone) = shared(&d);
    ends.lock().unwrap().push(Boundary::Prepared);
    assert_eq!(d.act(&phone, &id, LAST, ask()).0, 503);
    let other = said(&doc).replace("who?", "whose?");
    std::fs::write(annotations::path(&doc), &other).unwrap();
    let (status, body) = d.act_on(&d.again(), &phone, &id, LAST, ask());
    assert_eq!((status, &body["rule"]), (409, &json!("clash")));
    assert_eq!(said(&doc), other);
    assert_eq!(
        host::events_since(&doc, None).0.len(),
        1,
        "the agent hears of nothing new"
    );
    let copies = host::Paths::of(&doc).conflicts();
    assert!(copies.len() == 1 && std::fs::read_to_string(&copies[0]).unwrap().contains("why?"));
}
