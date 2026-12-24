//! The same rights over a real service, with blindrelay's own pairing and sessions.

use blindrelay::daemon::Handler;
use serde_json::json;

use crate::relay_common::{Desk, NOW, Phone, desk};

fn list(d: &Desk, s: &blindrelay::device::DeviceSession) -> String {
    let r = d.block_on(s.request("GET", "/documents", None)).unwrap();
    assert_eq!(r.status, 200);
    r.body.to_string()
}

/// Two devices with one name, and the second code used first.
pub fn codes_used_in_the_other_order() {
    let d = desk();
    let (a, ida) = d.shared("a.md", "apple");
    let (b, idb) = d.shared("b.md", "berry");
    let on = d.online();
    let codes = [&a, &b].map(|doc| d.share.invite(doc, NOW).unwrap());
    let (one, two) = (Phone::new(), Phone::new());
    two.pair_online(&d, &codes[1].code).unwrap();
    one.pair_online(&d, &codes[0].code).unwrap();
    for (phone, own, other, word, not) in [
        (&one, &ida, &idb, "apple", "berry"),
        (&two, &idb, &ida, "berry", "apple"),
    ] {
        let s = d.connect(&on, phone).unwrap();
        let all = list(&d, &s);
        assert!(all.contains(word) && !all.contains(not), "{all}");
        let get = |id: &str| d.block_on(s.request("GET", &format!("/documents/{id}"), None)).unwrap();
        assert_eq!(get(own).status, 200);
        let foreign = get(other);
        assert_eq!(foreign.status, 404);
        assert!(!foreign.body.to_string().contains(not));
    }
}

pub fn one_code_two_devices() {
    let d = desk();
    let (a, _) = d.shared("a.md", "apple");
    let on = d.online();
    let i = d.share.invite(&a, NOW).unwrap();
    let phones = [Phone::new(), Phone::new()];
    let won = std::thread::scope(|s| {
        let both = phones
            .each_ref()
            .map(|p| s.spawn(|| p.pair_online(&d, &i.code).is_ok()));
        both.map(|t| t.join().unwrap())
    });
    assert_eq!(won.iter().filter(|w| **w).count(), 1, "{won:?}");
    for (phone, won) in phones.iter().zip(won) {
        assert_eq!(d.connect(&on, phone).is_ok(), won);
    }
}

pub fn a_live_session_ends_with_its_right() {
    let d = desk();
    let (a, id) = d.shared("a.md", "apple");
    let on = d.online();
    let [one, two] = [(); 2].map(|()| d.device(&a));
    let (first, second) = (d.connect(&on, &one).unwrap(), d.connect(&on, &two).unwrap());
    let now = d.get(&two, &format!("/documents/{id}")).1;
    let wait = json!({ "after": now["version"], "wait": 25_000 });
    let path = format!("/documents/{id}/changes");
    d.block_on(async {
        let mut stream = first.subscribe(0).await.unwrap();
        let waiting = first.request("GET", &path, Some(wait));
        let revoke = async {
            // The wait is on when the helper counts the device as there.
            while !d.relay.there().contains(&one.id()) {
                tokio::task::yield_now().await;
            }
            d.share.revoke(&one.id(), NOW).unwrap().unwrap();
        };
        let (heard, ()) = tokio::join!(waiting, revoke);
        // Either the call hears that there is no such document, or the session went first.
        assert!(heard.is_err() || heard.as_ref().unwrap().status == 404, "{heard:?}");
        assert_eq!(stream.recv().await, None, "the stream ends with the session");
    });
    assert!(first.ended() && first.revoked(), "the device hears why");
    assert!(d.connect(&on, &one).is_err(), "and gets no new session");
    assert!(!second.ended());
    assert!(list(&d, &second).contains("apple"));
}

/// The device has another document, so its session goes on; the wait on this one does not.
pub fn a_waiting_call_ends_with_its_document() {
    let d = desk();
    let (a, id) = d.shared("a.md", "apple");
    let (b, _) = d.shared("b.md", "berry");
    let on = d.online();
    let phone = d.device(&a);
    assert!(d.pair(&phone, &d.share.invite(&b, NOW).unwrap()));
    let s = d.connect(&on, &phone).unwrap();
    let now = d.block_on(s.request("GET", &format!("/documents/{id}"), None)).unwrap();
    let wait = json!({ "after": now.body["version"], "wait": 25_000 });
    let path = format!("/documents/{id}/changes");
    let heard = d.block_on(async {
        let off = async { d.share.disable(&a, NOW).unwrap() };
        tokio::join!(s.request("GET", &path, Some(wait)), off).0
    });
    assert_eq!(heard.unwrap().status, 404);
    d.followed();
    assert!(!s.ended());
    let all = list(&d, &s);
    assert!(all.contains("berry") && !all.contains("apple"));
}

/// blindrelay's stream goes to every device alike, so nothing of a document may be in it.
pub fn the_common_stream_says_nothing() {
    let d = desk();
    let (a, id) = d.shared("a.md", "apple");
    let phone = d.device(&a);
    let mut stream = d.relay.subscribe();
    let ask = json!({ "do": "ask", "block": "goal", "text": "why?" });
    assert_eq!(d.act(&phone, &id, "action-01", ask).0, 200);
    assert!(stream.try_recv().is_err());
    assert_eq!(d.relay.events_since(0), []);
}
