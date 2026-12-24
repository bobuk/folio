//! One invitation: for one document, one device, once, for five minutes.

use blindrelay::devices::DeviceStore;
use blindrelay::pairing::PairingCode;
use folio::host::share::{INVITATION, PREFIX};

use crate::relay_common::{NOW, Phone, desk};

pub fn one_device() {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let i = d.share.invite(&doc, NOW).unwrap();
    let (first, second) = (Phone::new(), Phone::new());
    assert!(d.pair(&first, &i));
    assert!(!d.pair(&second, &i), "used once");
    assert!(!d.pair(&first, &i), "by the same device too");
    assert_eq!(d.get(&first, &format!("/documents/{id}")).0, 200);
    assert_eq!(d.get(&second, &format!("/documents/{id}")).0, 404);
    assert!(d.share.state().unwrap().open_invitations(&id, NOW).is_empty());
}

pub fn one_of_many() {
    let d = desk();
    let (doc, _) = d.shared("a.md", "apple");
    let i = d.share.invite(&doc, NOW).unwrap();
    let start = std::sync::Barrier::new(12);
    let taken = std::thread::scope(|s| {
        let all: Vec<_> = (0..12)
            .map(|_| {
                s.spawn(|| {
                    start.wait();
                    d.pair(&Phone::new(), &i)
                })
            })
            .collect();
        all.into_iter().map(|t| t.join().unwrap()).filter(|won| *won).count()
    });
    assert_eq!(taken, 1);
    assert_eq!(d.share.state().unwrap().devices.len(), 1);
}

pub fn five_minutes() {
    assert_eq!(INVITATION, 300);
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    let [late, just] = [(); 2].map(|()| d.share.invite(&doc, NOW).unwrap());
    assert_eq!(late.expires, NOW + 300);
    d.set_clock(NOW + 299);
    assert!(d.pair(&Phone::new(), &just), "the last second");
    d.set_clock(NOW + 300);
    assert!(!d.pair(&Phone::new(), &late), "the library's ten minutes do not count");
    assert!(d.share.state().unwrap().open_invitations(&id, NOW + 300).is_empty());
}

pub fn cancelled() {
    let d = desk();
    let (doc, _) = d.shared("a.md", "apple");
    let [gone, stays] = [(); 2].map(|()| d.share.invite(&doc, NOW).unwrap());
    assert!(d.share.cancel(&gone.id, NOW).unwrap());
    assert!(!d.share.cancel(&gone.id, NOW).unwrap(), "it is not there any more");
    assert!(!d.pair(&Phone::new(), &gone));
    assert!(d.pair(&Phone::new(), &stays));
}

/// Between the secret and the device's entry the person may change their mind.
pub fn begun_and_gone() {
    let d = desk();
    let (doc, _) = d.shared("a.md", "apple");
    let cancel = |id: &str| assert!(d.share.cancel(id, NOW).unwrap());
    let off = |_: &str| assert!(d.share.disable(&doc, NOW).unwrap() > 0);
    type Way<'a> = &'a dyn Fn(&str);
    let ends: [(&str, Way); 3] = [
        ("cancelled", &cancel),
        ("ended", &|_| d.set_clock(NOW + 300)),
        ("switched off", &off),
    ];
    for (how, end) in ends {
        d.set_clock(NOW);
        let i = d.share.invite(&doc, NOW).unwrap();
        assert!(d.relay.take_offer(&i.id, 0).is_some());
        end(&i.id);
        let phone = Phone::new();
        assert!(d.relay.add(phone.asks(&i.id)).revoked, "{how}");
        assert!(d.relay.active(&phone.keys.public).is_none(), "{how}");
        assert_eq!(d.get(&phone, "/documents").0, 404, "{how}");
    }
}

/// An offer the library would make by itself knows no document.
pub fn unbound() {
    let d = desk();
    d.shared("a.md", "apple");
    d.relay.put_offer("0011223344556677", [7; 32], (NOW + 600) as u64);
    assert_eq!(d.relay.take_offer("0011223344556677", NOW as u64), None);
    assert!(d.relay.add(Phone::new().asks("0011223344556677")).revoked);
    assert!(d.share.state().unwrap().devices.is_empty());
}

pub fn prefix() {
    let d = desk();
    let (doc, _) = d.shared("a.md", "apple");
    let i = d.share.invite(&doc, NOW).unwrap();
    assert_eq!(PREFIX, "folio1");
    assert!(i.code.starts_with("folio1:"));
    assert!(PairingCode::parse("notes1", &i.code).is_err());
    assert!(!format!("{i:?}").contains(&i.code[8..20]), "a log of it has no secret");
}
