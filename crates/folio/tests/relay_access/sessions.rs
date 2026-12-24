//! The same rights over a real service, with blindrelay's own pairing and sessions.

use blindrelay::daemon::Handler;
use blindrelay::device::DeviceSession;
use blindrelay::devices::DeviceStore;
use blindrelay::envelope::ApiEvent;
use folio::host::DocFile;
use serde_json::json;
use tokio::sync::mpsc::Receiver;

use crate::relay_common::{Desk, LONG, NOW, Online, Phone, desk};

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
    hears_it_is_out(&d, &on, &one);
    assert!(d.connect(&on, &Phone::new()).is_err(), "a stranger gets no session");
    assert!(!second.ended());
    assert!(list(&d, &second).contains("apple"));
}

/// Pairs over the service and opens a session with a stream, as fast as it goes: mostly between two
/// looks of the helper.
fn comes_in(d: &Desk, on: &Online, phone: &Phone, doc: &DocFile) -> Live {
    let code = d.share.invite(doc, NOW).unwrap().code;
    phone.pair_online(d, &code).unwrap();
    live(d, on, phone)
}

fn live(d: &Desk, on: &Online, phone: &Phone) -> Live {
    let session = d.connect(on, phone).unwrap();
    let stream = d.block_on(session.subscribe(0)).unwrap();
    (session, stream)
}

type Live = (DeviceSession, Receiver<ApiEvent>);

/// Once the helper has followed the change, the session and its stream end and the device hears why.
fn is_out(d: &Desk, (session, mut stream): Live) {
    d.followed();
    let end = d.block_on(async { tokio::time::timeout(LONG, stream.recv()).await });
    assert_eq!(end.expect("the stream ends"), None);
    assert!(session.ended() && session.revoked());
}

/// One that was away gets a session, in which every call is refused and which says why it ends.
fn hears_it_is_out(d: &Desk, on: &Online, phone: &Phone) {
    let session = d.connect(on, phone).expect("it hears that it is out");
    d.block_on(async {
        let stream = session.subscribe(0).await;
        // Either the refusal, or the end of the session came first.
        let heard = session.request("GET", "/documents", None).await;
        assert!(heard.is_err() || heard.unwrap().status == 404);
        if let Ok(mut stream) = stream {
            let end = tokio::time::timeout(LONG, stream.recv()).await;
            assert_eq!(end.expect("the stream ends"), None);
        }
    });
    assert!(session.ended() && session.revoked());
}

/// It would keep the helper by coming again and again.
pub fn with_nothing_shared_nobody_comes_in() {
    let d = desk();
    let (a, _) = d.shared("a.md", "apple");
    let (b, _) = d.shared("b.md", "berry");
    let phone = d.device(&a);
    d.share.disable(&a, NOW).unwrap();
    assert!(d.relay.active(&phone.info().key).unwrap().revoked);
    d.share.disable(&b, NOW).unwrap();
    assert!(d.relay.active(&phone.info().key).is_none());
}

pub fn a_right_taken_right_after_the_pairing() {
    let d = desk();
    let (a, _) = d.shared("a.md", "apple");
    let on = d.online();
    let other = d.connect(&on, &d.device(&a)).unwrap();
    for _ in 0..3 {
        let phone = Phone::new();
        let live = comes_in(&d, &on, &phone, &a);
        d.share.revoke(&phone.id(), NOW).unwrap().unwrap();
        is_out(&d, live);
        hears_it_is_out(&d, &on, &phone);

        let (b, _) = d.shared("b.md", "berry");
        let live = comes_in(&d, &on, &Phone::new(), &b);
        d.share.disable(&b, NOW).unwrap();
        is_out(&d, live);
    }
    assert!(!other.ended() && list(&d, &other).contains("apple"));
}

pub fn let_in_again_and_revoked_at_once() {
    let d = desk();
    let (a, _) = d.shared("a.md", "apple");
    let on = d.online();
    let phone = Phone::new();
    for _ in 0..4 {
        let live = comes_in(&d, &on, &phone, &a);
        d.share.revoke(&phone.id(), NOW).unwrap().unwrap();
        is_out(&d, live);
    }
}

/// More devices than the library keeps in mind for one session.
pub fn a_document_of_many_devices() {
    let d = desk();
    let (a, _) = d.shared("a.md", "apple");
    let on = d.online();
    let all: Vec<Live> = (0..40).map(|_| live(&d, &on, &d.device(&a))).collect();
    d.share.disable(&a, NOW).unwrap();
    for live in all {
        // With nothing shared the helper leaves; it is gone only after everybody heard.
        is_out(&d, live);
    }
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
