//! The same act sent again.

use std::sync::Barrier;

use folio::host;
use serde_json::{Value, json};

use crate::common::tree;
use crate::relay_common::{NOW, desk};

fn ask(text: &str) -> Value {
    json!({ "do": "ask", "block": "goal", "text": text })
}

pub fn the_same_act_again() {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let first = d.act(&phone, &id, "action-01", ask("why?"));
    assert_eq!(first.0, 200, "{}", first.1);
    assert_eq!(first.1["events"][0]["message"], "t0001.1");
    let was = (tree(&d.computer.path()), tree(doc.state()));
    d.set_clock(NOW + 1000);
    // The answer was lost: the device asks for it, or sends the act again, also after a restart
    // and with the fields in another order.
    let again: Value = serde_json::from_str(r#"{ "text": "why?", "block": "goal", "do": "ask" }"#).unwrap();
    for r in [&d.relay, &d.again()] {
        assert_eq!(d.act_on(r, &phone, &id, "action-01", again.clone()), first);
        let kept = d.call_to(r, &phone, "GET", &format!("/documents/{id}/actions/action-01"), None);
        assert_eq!(kept, first);
    }
    assert_eq!((tree(&d.computer.path()), tree(doc.state())), was);
    // The same words with a new id are a new question.
    assert_eq!(d.act(&phone, &id, "action-02", ask("why?")).0, 200);
    assert_eq!(host::document(&doc).unwrap().threads.len(), 2);
}

pub fn other_contents() {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let first = d.act(&phone, &id, "action-01", ask("why?"));
    let was = (tree(&d.computer.path()), tree(doc.state()));
    for other in [ask("why not?"), json!({ "do": "done" })] {
        let (status, body) = d.act(&phone, &id, "action-01", other);
        assert_eq!((status, &body["rule"]), (409, &json!("action_reused")));
    }
    assert_eq!((tree(&d.computer.path()), tree(doc.state())), was);
    assert_eq!(d.act(&phone, &id, "action-01", ask("why?")), first);
}

pub fn many_at_once() {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let start = Barrier::new(8);
    let all = std::thread::scope(|s| {
        let all: Vec<_> = (0..8)
            .map(|n| {
                let (d, phone, id, start) = (&d, &phone, &id, &start);
                s.spawn(move || {
                    // Half of them in another process, as far as folio can tell.
                    let relay = if n % 2 == 0 { d.relay.clone() } else { d.again() };
                    start.wait();
                    d.act_on(&relay, phone, id, "action-01", ask("why?"))
                })
            })
            .collect();
        all.into_iter().map(|t| t.join().unwrap()).collect::<Vec<_>>()
    });
    assert!(all.iter().all(|r| r.0 == 200 && *r == all[0]), "{all:?}");
    assert_eq!(host::document(&doc).unwrap().threads.len(), 1);
    assert_eq!(host::events_since(&doc, None).0.len(), 1);
}

pub fn a_refusal_is_kept() {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let base = d.version(&phone, &id, "goal");
    let edit = |text: &str| json!({ "do": "edit", "block": "goal", "base": base, "text": text });
    assert_eq!(d.act(&phone, &id, "action-01", edit("Keep them.")).0, 200);
    let stale = d.act(&phone, &id, "action-02", edit("Keep all of them."));
    assert_eq!((stale.0, &stale.1["rule"]), (409, &json!("stale")));
    // The block has its old words again, so the act would go through now: it was refused, and
    // stays so.
    let now = d.version(&phone, &id, "goal");
    let back = json!({ "do": "edit", "block": "goal", "base": now, "text": "Keep every apple in one place." });
    assert_eq!(d.act(&phone, &id, "action-03", back).0, 200);
    assert_eq!(d.version(&phone, &id, "goal"), base);
    assert_eq!(d.act(&phone, &id, "action-02", edit("Keep all of them.")), stale);
    assert_eq!(d.act(&phone, &id, "action-04", edit("Keep all of them.")).0, 200);
}

pub fn what_passes_is_not_kept() {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let good = std::fs::read(&*doc).unwrap();
    std::fs::remove_file(&*doc).unwrap();
    assert_eq!(d.act(&phone, &id, "action-01", ask("why?")).0, 503);
    assert_eq!(d.get(&phone, &format!("/documents/{id}/actions/action-01")).0, 404);
    std::fs::write(&*doc, good).unwrap();
    assert_eq!(d.act(&phone, &id, "action-01", ask("why?")).0, 200);
}

pub fn a_kept_answer_is_not_the_document() {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let first = d.act(&phone, &id, "action-01", ask("why?"));
    let seen = d.get(&phone, &format!("/documents/{id}")).1;
    let close = folio_core::Op::person(folio_core::Kind::CloseThread {
        thread: "t0001".parse().unwrap(),
    });
    host::apply(&doc, close, NOW).unwrap();
    assert_eq!(
        d.act(&phone, &id, "action-01", ask("why?")),
        first,
        "what came of it then"
    );
    let after = json!({ "after": seen["version"] });
    let (status, now) = d.call(&phone, "GET", &format!("/documents/{id}/changes"), Some(after));
    assert_eq!(status, 200);
    assert_ne!(now["version"], seen["version"]);
    assert_ne!(now["document"], seen["document"], "the document has what came since");
    assert!(first.1.get("document").is_none() && first.1.get("version").is_none());
}
