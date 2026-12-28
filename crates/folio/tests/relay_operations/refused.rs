//! What a device cannot do, and what it hears.

use folio::host;
use folio_core::{Kind, Op};
use serde_json::{Value, json};

use crate::common::tree;
use crate::relay_common::{NOW, desk};

/// `ops` are refused as no act at all, and leave everything as it is.
fn malformed(ops: &[Value]) {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    assert_eq!(
        d.act(
            &phone,
            &id,
            "action-01",
            json!({ "do": "ask", "block": "goal", "text": "why?" })
        )
        .0,
        200
    );
    let was = (tree(&d.computer.path()), tree(doc.state()));
    for op in ops {
        let (status, body) = d.act(&phone, &id, "action-02", op.clone());
        assert_eq!((status, &body["rule"]), (400, &json!("malformed")), "{op}: {body}");
    }
    assert_eq!((tree(&d.computer.path()), tree(doc.state())), was);
}

pub fn no_act_of_an_agent() {
    let base = "0".repeat(32);
    let text = json!({ "kind": "text", "text": "x" });
    malformed(&[
        json!({ "do": "answer", "thread": "t0001", "text": "x" }),
        json!({ "do": "suggest", "thread": "t0001", "base": base, "text": "x" }),
        json!({ "do": "revise", "block": "goal", "base": base, "content": text }),
        json!({ "do": "add", "block": { "id": "x", "content": text } }),
        json!({ "do": "remove", "block": "goal", "base": base }),
        json!({ "do": "write", "tldr": {}, "blocks": [] }),
        json!({ "do": "tldr", "tldr": {} }),
        json!({ "do": "report", "message": "t0001.1", "activation": 1, "report": {} }),
        json!({ "do": "settle", "decision": "store", "blocks": [] }),
        json!({ "do": "working", "message": "t0001.1" }),
        json!({ "do": "call_agent" }),
        json!({ "do": "stop_agent" }),
        json!({ "do": "create_tasks" }),
        json!({ "do": "keep_unfinished", "text": "x" }),
        json!({ "do": "undo" }),
        json!({ "do": "restore", "block": "goal" }),
        json!({ "do": "reanchor", "thread": "t0001" }),
        json!({ "op": "answer", "thread": "t0001", "text": "x" }),
        json!("done"),
        json!(null),
    ]);
}

pub fn nobody_chooses_the_author() {
    malformed(&[
        json!({ "do": "reply", "thread": "t0001", "text": "x", "by": "agent" }),
        json!({ "do": "reply", "thread": "t0001", "text": "x", "by": "person" }),
        json!({ "do": "ask", "block": "goal", "text": "x", "author": "daemon" }),
        json!({ "do": "done", "by": "daemon" }),
        json!({ "do": "done", "at": 5 }),
        json!({ "do": "reopen", "as": "agent" }),
        json!({ "do": "ask", "block": "goal", "text": "x", "thread": "t0001" }),
        json!({ "do": "pick", "block": "store", "option": 0 }),
        json!({ "do": "ask", "block": "goal", "text": "   " }),
        json!({ "do": "ask", "block": "goal", "text": "x", "range": { "start": 0, "end": 4 } }),
    ]);
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let body = json!({ "action": "action-01", "op": { "do": "done" }, "device": "another" });
    let (status, _) = d.call(&phone, "POST", &format!("/documents/{id}/actions"), Some(body));
    assert_eq!(status, 400, "nor the device");
    let long = "x".repeat(65 * 1024);
    let (status, body) = d.act(
        &phone,
        &id,
        "action-01",
        json!({ "do": "ask", "block": "goal", "text": long }),
    );
    assert_eq!((status, &body["rule"]), (413, &json!("too_long")));
}

pub fn only_the_contract() {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let at = format!("/documents/{id}");
    let calls = [
        ("DELETE", at.clone()),
        ("PUT", at.clone()),
        ("POST", at.clone()),
        ("GET", format!("{at}/")),
        ("GET", format!("{at}/history")),
        ("GET", format!("{at}/unfinished")),
        ("GET", format!("{at}/files/a.md")),
        ("GET", format!("{at}/tasks")),
        ("POST", format!("{at}/agent")),
        ("POST", "/share".into()),
        ("GET", "/documents?all=1".into()),
    ];
    for (method, path) in calls {
        let (status, body) = d.call(&phone, method, &path, None);
        assert_eq!((status, &body["rule"]), (404, &json!("no_call")), "{method} {path}");
    }
}

/// The version changes with each writer; the wait gives the document whole.
pub fn a_wait_hears() {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let phone = d.device(&doc);
    let path = format!("/documents/{id}/changes");
    let mut version = Value::Null;
    let mut next = |change: &dyn Fn()| {
        let after = json!({ "after": version });
        let (status, now) = d.block_on(async {
            let mut waiting = std::pin::pin!(ask(&d, &phone, &path, after));
            // One turn of the wait before the change: it is on by then.
            let early = futures(&mut waiting).await;
            change();
            match early {
                Some(r) => r,
                None => waiting.await,
            }
        });
        assert_eq!(status, 200, "{now}");
        assert_ne!(now["version"], version);
        version = now["version"].clone();
        now
    };
    let first = next(&|| ());
    assert_eq!(first["document"]["threads"], json!([]));
    let ask = Kind::Ask {
        thread: None,
        block: "goal".into(),
        range: None,
        text: "why?".into(),
        kind: Default::default(),
    };
    let asked = next(&|| drop(host::apply(&doc, Op::person(ask.clone()), NOW).unwrap()));
    assert_eq!(asked["pending"], json!(["t0001.1"]));
    let answer = Kind::Answer {
        thread: "t0001".parse().unwrap(),
        to: None,
        text: "since".into(),
    };
    let answered = next(&|| drop(host::apply(&doc, Op::agent(answer.clone()), NOW).unwrap()));
    assert_eq!(answered["pending"], json!([]));
    let by_hand = next(&|| {
        let text = std::fs::read_to_string(&*doc).unwrap();
        // In one step: a plain write empties the file first, and the wait could hear of that.
        let new = doc.with_extension("new");
        std::fs::write(&new, text.replace("Keep every", "Keep each")).unwrap();
        std::fs::rename(&new, &*doc).unwrap();
    });
    assert!(by_hand["document"].to_string().contains("Keep each apple"));
    let listens = next(&|| host::status::heartbeat(&doc, NOW, true).unwrap());
    assert_eq!(listens["agent"]["listening"], true);
    let same = json!({ "after": version, "wait": 0 });
    let (_, body) = d.call(&phone, "GET", &path, Some(same));
    assert_eq!(body, json!({ "version": version, "unchanged": true }));
}

async fn ask(
    d: &crate::relay_common::Desk,
    phone: &crate::relay_common::Phone,
    path: &str,
    body: Value,
) -> (u16, Value) {
    use blindrelay::daemon::Handler;
    let req = blindrelay::envelope::ApiRequest {
        method: "GET".into(),
        path: path.into(),
        body: Some(body),
    };
    let r = d.relay.request(phone.info(), req).await;
    (r.status, r.body)
}

/// Polls once.
async fn futures<F: Future + Unpin>(f: &mut F) -> Option<F::Output> {
    std::future::poll_fn(|cx| {
        std::task::Poll::Ready(match std::pin::Pin::new(&mut *f).poll(cx) {
            std::task::Poll::Ready(r) => Some(r),
            std::task::Poll::Pending => None,
        })
    })
    .await
}
