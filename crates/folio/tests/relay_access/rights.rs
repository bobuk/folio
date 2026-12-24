//! What a device may open, call by call.

use serde_json::{Value, json};

use crate::common::{command, names, tree};
use crate::relay_common::{Desk, NOW, Phone, desk};

fn titles(v: &Value) -> Vec<&str> {
    let all = v["documents"].as_array().unwrap();
    all.iter().map(|d| d["title"].as_str().unwrap()).collect()
}

fn ask(text: &str) -> Value {
    json!({ "do": "ask", "block": "goal", "text": text })
}

pub fn a_new_home_shares_nothing() {
    let c = crate::common::sandbox();
    let share = folio::host::share::Share::of(&c.home());
    let o = share.overview(NOW).unwrap();
    assert!(o.documents.is_empty() && o.devices.is_empty() && o.address.is_none());
    share.ensure().unwrap();
    assert_eq!(names(&c.home_dir()), Vec::<String>::new(), "looking writes nothing");
    let doc = crate::common::folio(&c.path(), &["new", "a.md", "--title", "A"], None);
    assert_eq!(doc.code, 0);
    let refused = share.invite(&c.doc("a.md"), NOW).unwrap_err();
    assert!(refused.to_string().contains("not shared"), "{refused}");
}

/// Every call there is, on a document the device may not open: one answer, and nothing changes.
fn every_call(d: &Desk, phone: &Phone, id: &str) -> Vec<(u16, String)> {
    let at = format!("/documents/{id}");
    let act = |op: Value| Some(json!({ "action": "stranger-1", "op": op }));
    let calls = [
        ("GET", at.clone(), None),
        ("GET", format!("{at}/changes"), Some(json!({ "wait": 0 }))),
        ("GET", format!("{at}/changes"), Some(json!({ "after": "x", "wait": 0 }))),
        ("POST", format!("{at}/actions"), act(ask("let me in"))),
        ("POST", format!("{at}/actions"), act(json!({ "do": "done" }))),
        ("POST", format!("{at}/actions"), Some(json!({ "broken": true }))),
        ("GET", format!("{at}/actions/stranger-1"), None),
        ("GET", format!("{at}/actions/x"), None),
    ];
    let all = calls.into_iter().map(|(method, path, body)| {
        let (status, body) = d.call(phone, method, &path, body);
        (status, body.to_string())
    });
    all.collect()
}

pub fn a_strangers_id_says_nothing() {
    let d = desk();
    let (a, _) = d.shared("a.md", "apple");
    let (b, foreign) = d.shared("b.md", "berry");
    let private = d.file("c.md", "cherry");
    let phone = d.device(&a);
    let was = tree(&d.computer.path());
    let want = every_call(&d, &phone, "00000000000000000000000000000000");
    assert!(want.iter().all(|(s, b)| *s == 404 && b == &want[0].1), "{want:?}");
    let path = |p: &std::path::Path| p.to_str().unwrap().to_string();
    let encoded = path(&private).replace('/', "%2F");
    for id in [foreign.as_str(), "..", "c.md", "%2e%2e%2fc.md", &encoded, ""] {
        assert_eq!(every_call(&d, &phone, id), want, "{id:?}");
    }
    // A path has slashes of its own, so it is no call at all.
    for id in [path(&private), path(&b), "../c.md".into(), "a/../../c.md".into()] {
        for (status, body) in every_call(&d, &phone, &id) {
            assert_eq!(status, 404, "{id}: {body}");
            assert!(!body.contains("cherry") && !body.contains("berry"), "{body}");
        }
    }
    assert_eq!(tree(&d.computer.path()), was);
    let (_, list) = d.get(&phone, "/documents");
    assert_eq!(titles(&list), ["Plan apple"]);
    for (method, path) in [
        ("GET", "/"),
        ("GET", "/files"),
        ("PUT", "/documents"),
        ("POST", "/share/stop"),
    ] {
        assert_eq!(d.call(&phone, method, path, None).0, 404, "{method} {path}");
    }
}

pub fn an_answer_names_no_file() {
    let d = desk();
    let (a, id) = d.shared("a.md", "apple");
    let phone = d.device(&a);
    let home = d.computer.path().parent().unwrap().to_str().unwrap().to_string();
    let mut said = vec![
        d.get(&phone, "/documents").1,
        d.get(&phone, &format!("/documents/{id}")).1,
        d.act(&phone, &id, "action-01", ask("why?")).1,
        d.act(
            &phone,
            &id,
            "action-02",
            json!({ "do": "reply", "thread": "t0099", "text": "x" }),
        )
        .1,
    ];
    for (text, status) in [("Ordinary text.\n", 200), ("---\nfolio: 9\n---\n\nNewer.\n", 503)] {
        std::fs::write(&*a, text).unwrap();
        let (s, body) = d.get(&phone, &format!("/documents/{id}"));
        assert_eq!(s, status, "{body}");
        said.push(body);
    }
    std::fs::remove_file(&*a).unwrap();
    said.push(d.get(&phone, "/documents").1);
    let (status, body) = d.act(&phone, &id, "action-03", ask("still there?"));
    assert_eq!((status, &body["rule"]), (503, &json!("unreadable")));
    said.push(body);
    for s in said {
        let s = s.to_string();
        assert!(!s.contains(&home) && !s.contains("a.md"), "{s}");
    }
}

pub fn a_kept_answer_needs_the_right() {
    let d = desk();
    let (a, id) = d.shared("a.md", "apple");
    let (one, two) = (d.device(&a), d.device(&a));
    let first = d.act(&one, &id, "the-same-id", ask("mine"));
    assert_eq!(first.0, 200);
    let kept = format!("/documents/{id}/actions/the-same-id");
    assert_eq!(d.get(&one, &kept), first);
    // The other device knows the id, but the action is not its own.
    assert_eq!(d.get(&two, &kept).1["rule"], "no_action");
    let second = d.act(&two, &id, "the-same-id", ask("and mine"));
    assert_ne!(second.1, first.1, "its own action with that id");
    d.share.revoke(&one.id(), NOW).unwrap().unwrap();
    assert_eq!(d.get(&one, &kept).1["rule"], "no_document");
    assert_eq!(d.act(&one, &id, "the-same-id", ask("mine")).1["rule"], "no_document");
    assert_eq!(d.get(&two, &kept), second);
}

pub fn a_revoked_device_leaves_another() {
    let d = desk();
    let (a, id) = d.shared("a.md", "apple");
    let (one, two) = (d.device(&a), d.device(&a));
    let names: Vec<String> = d
        .share
        .state()
        .unwrap()
        .devices
        .iter()
        .map(|d| d.name.clone())
        .collect();
    assert_eq!(names[0], names[1], "they say the same of themselves");
    d.share.revoke(&one.id(), NOW).unwrap().unwrap();
    assert!(every_call(&d, &one, &id).iter().all(|(s, _)| *s == 404));
    assert_eq!(d.get(&one, "/documents").0, 404);
    assert_eq!(d.get(&two, &format!("/documents/{id}")).0, 200);
    assert_eq!(d.act(&two, &id, "action-01", ask("still me")).0, 200);
    assert_eq!(d.share.revoke("nobody", NOW).unwrap(), None);
    let o = d.share.overview(NOW).unwrap();
    assert_eq!(o.devices.iter().map(|d| d.documents.len()).collect::<Vec<_>>(), [0, 1]);
    // It comes back only with a new invitation, and then only to that document.
    let (b, _) = d.shared("b.md", "berry");
    assert!(d.pair(&one, &d.share.invite(&b, NOW).unwrap()));
    assert_eq!(titles(&d.get(&one, "/documents").1), ["Plan berry"]);
}

pub fn a_document_switched_off() {
    let d = desk();
    let (a, id) = d.shared("a.md", "apple");
    let (b, _) = d.shared("b.md", "berry");
    let phone = d.device(&a);
    assert!(d.pair(&phone, &d.share.invite(&b, NOW).unwrap()));
    let open = d.share.invite(&a, NOW).unwrap();
    assert_eq!(titles(&d.get(&phone, "/documents").1), ["Plan apple", "Plan berry"]);
    d.share.disable(&a, NOW).unwrap();
    assert!(every_call(&d, &phone, &id).iter().all(|(s, _)| *s == 404));
    assert!(!d.pair(&Phone::new(), &open), "its invitation went too");
    assert_eq!(titles(&d.get(&phone, "/documents").1), ["Plan berry"]);
    // Shared again it is another document to the devices of before.
    let new = d.share.enable(&a, NOW).unwrap().id;
    assert_ne!(new, id);
    for id in [&id, &new] {
        assert!(every_call(&d, &phone, id).iter().all(|(s, _)| *s == 404));
    }
    d.share.disable_all(NOW).unwrap();
    assert_eq!(d.get(&phone, "/documents").0, 404);
}

#[cfg(unix)]
pub fn a_link_in_its_place() {
    let d = desk();
    let (a, id) = d.shared("a.md", "apple");
    let secret = d.file("c.md", "cherry");
    let phone = d.device(&a);
    std::fs::remove_file(&*a).unwrap();
    std::os::unix::fs::symlink(&*secret, &*a).unwrap();
    let was = std::fs::read(&*secret).unwrap();
    assert!(
        every_call(&d, &phone, &id)
            .iter()
            .all(|(s, b)| *s == 404 && !b.contains("cherry"))
    );
    assert!(!d.get(&phone, "/documents").1.to_string().contains("cherry"));
    assert_eq!(std::fs::read(&*secret).unwrap(), was);
}

#[cfg(not(unix))]
pub fn a_link_in_its_place() {}

pub fn the_rights_are_private() {
    let d = desk();
    let was = tree(&d.computer.path());
    let doc = d.file("a.md", "apple");
    let text = std::fs::read(&*doc).unwrap();
    let id = d.share.enable(&doc, NOW).unwrap().id;
    let i = d.share.invite(&doc, NOW).unwrap();
    let phone = d.device(&doc);
    let dir = d.computer.home().state().join("share");
    let file = std::fs::read_to_string(dir.join("access.json")).unwrap();
    for part in [&id, &i.id, &phone.id()] {
        assert!(file.contains(part.as_str()), "{part}");
    }
    assert_eq!(std::fs::read(&*doc).unwrap(), text, "the document does not change");
    assert_eq!(tree(&d.computer.path()).len(), was.len() + 1, "nothing beside it");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&dir.join("access.json"))), (0o700, 0o600));
    }
}

pub fn a_damaged_file_lets_nobody_in() {
    let d = desk();
    let (a, id) = d.shared("a.md", "apple");
    let phone = d.device(&a);
    let file = d.computer.home().state().join("share/access.json");
    let good = std::fs::read_to_string(&file).unwrap();
    for bad in ["{", "{}", &good.replace("\"folio_share\": 1", "\"folio_share\": 9")] {
        std::fs::write(&file, bad).unwrap();
        assert_ne!(d.get(&phone, &format!("/documents/{id}")).0, 200, "{bad}");
        assert_ne!(d.get(&phone, "/documents").0, 200);
        assert!(d.share.enable(&a, NOW).is_err(), "it is not written over");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), bad);
    }
    std::fs::write(&file, good).unwrap();
    assert_eq!(d.get(&phone, &format!("/documents/{id}")).0, 200);
}

pub fn only_the_person_shares() {
    let d = desk();
    d.file("a.md", "apple");
    for args in [
        vec!["share", "on", "a.md"],
        vec!["share", "stop"],
        vec!["share", "invite", "a.md"],
    ] {
        let out = command(&d.computer.path())
            .args(&args)
            .env("FOLIO_RUN", "r1")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(4), "{args:?}");
    }
    assert!(d.share.state().unwrap().documents.is_empty());
}
