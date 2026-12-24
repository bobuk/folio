//! What the person presses, and what the command line and a device see of it.

use folio::host::DocFile;
use folio::host::share::helper::{Duty, Helper};
use folio::relay::helper::serve;
use folio::window::FileHost;
use rune::Key;
use serde_json::Value;

use crate::common::folio;
use crate::common::window::Win;
use crate::relay_common::{Desk, NOW, Phone, desk};

pub const SIZE: (f32, f32) = (980.0, 1200.0);

/// folio's window with the sharing of this desk. Its clock is the computer's, and so is the
/// clock of the invitations it makes.
pub fn window(d: &Desk, doc: &DocFile) -> Win {
    d.set_clock(folio::host::now());
    Win::open(FileHost::new(doc).with_share(d.share.clone()), SIZE)
}

pub fn opened(d: &Desk, doc: &DocFile) -> Win {
    let mut w = window(d, doc);
    w.press("share");
    w
}

/// The code on the page: whole, in parts short enough for any line.
pub fn code(w: &Win) -> String {
    let shown = w.says("share-code");
    assert!(shown.split(' ').all(|part| part.len() <= 8), "{shown}");
    let code = shown.replace(' ', "");
    assert!(code.starts_with("folio1:"), "{code}");
    code
}

/// The invitation of a code, as a device takes it.
fn let_in(d: &Desk, code: &str) -> Option<Phone> {
    let offer = blindrelay::pairing::PairingCode::parse("folio1", code)
        .unwrap()
        .offer_id();
    let i = folio::host::share::Invitation {
        id: offer,
        code: code.into(),
        expires: 0,
    };
    let phone = Phone::new();
    d.pair(&phone, &i).then_some(phone)
}

/// The window looks at the state again, as it does each second.
pub fn look(w: &mut Win) {
    w.rt.update(|s, _| {
        s.toggle_share();
        s.toggle_share();
    });
    w.rest();
}

/// It is not on the page once what was pressed has faded.
fn gone(w: &mut Win, key: &str) -> bool {
    w.frames(30);
    !w.has(key)
}

fn cli(d: &Desk, args: &[&str]) -> Value {
    let r = folio(&d.computer.path(), &[&["share"], args].concat(), None);
    assert_eq!(r.code, 0, "{}", r.err);
    serde_json::from_str(&r.out).unwrap_or(Value::Null)
}

pub fn from_nothing_to_a_device() {
    let d = desk();
    let state = d.computer.home().state().join("share");
    std::fs::remove_dir_all(&state).unwrap();
    let doc = d.file("a.md", "apple");
    let mut w = opened(&d, &doc);
    assert!(!state.exists(), "to look at the panel writes nothing");
    assert!(!w.has("share-on") && !w.has("share-turn-on"), "a service comes first");
    w.press("share-address-field");
    w.type_text("wss://relay.example");
    w.key(Key::Enter, false);
    assert!(w.says("share-address").contains("wss://relay.example"));
    assert!(w.says("share-state").contains("this computer only"));
    assert!(!w.has("share-invite"));
    w.press("share-turn-on");
    assert!(w.has("share-on"), "the bar says that it is open");
    w.press("share-invite");
    let code = code(&w);
    let status = cli(&d, &["status", "--json"]);
    assert_eq!(status["address"], "wss://relay.example");
    assert_eq!(status["documents"][0]["path"], doc.to_str().unwrap());
    assert_eq!(status["documents"][0]["invitations"].as_array().unwrap().len(), 1);
    let phone = let_in(&d, &code).expect("the code is good");
    look(&mut w);
    assert!(!w.has("share-code"), "a used code goes from the page");
    let row = format!("share-device-{}", phone.id());
    assert!(w.says(&row).contains("My phone (phone)"), "{}", w.says(&row));
    assert_eq!(cli(&d, &["devices", "--json"])[0]["id"], phone.id());
}

pub fn a_wrong_address() {
    let d = desk();
    let doc = d.file("a.md", "apple");
    let mut w = opened(&d, &doc);
    w.press("share-address-edit");
    w.press("share-address-field");
    w.key(Key::Command('a'), true);
    w.type_text("https://relay.example/?token=word");
    w.press("share-address-save");
    assert!(
        w.says("share-error").contains("not the address"),
        "{}",
        w.says("share-body")
    );
    assert_eq!(d.share.state().unwrap().address.as_deref(), Some("ws://127.0.0.1:9"));
    assert!(w.has("share-address-field"), "the words stay to be corrected");
}

pub fn cancelled() {
    let d = desk();
    let doc = d.file("a.md", "apple");
    let mut w = opened(&d, &doc);
    w.press("share-turn-on");
    w.press("share-invite");
    let first = code(&w);
    w.press("share-cancel");
    assert!(gone(&mut w, "share-code"));
    assert!(let_in(&d, &first).is_none());
    // One of the command line is in the window too, with no code of its own.
    let other = cli(&d, &["invite", "a.md", "--json"]);
    look(&mut w);
    let key = format!("share-cancel-{}", other["id"].as_str().unwrap());
    assert!(!w.says("share-body").contains(other["code"].as_str().unwrap()));
    w.press(&key);
    assert!(gone(&mut w, &key));
    assert!(let_in(&d, other["code"].as_str().unwrap()).is_none());
}

pub fn revoked() {
    let d = desk();
    let (doc, id) = d.shared("a.md", "apple");
    d.set_clock(folio::host::now());
    let (one, two) = (d.device(&doc), d.device(&doc));
    let mut w = opened(&d, &doc);
    w.press(&format!("share-revoke-{}", one.id()));
    let path = format!("/documents/{id}");
    assert_eq!((d.get(&one, &path).0, d.get(&two, &path).0), (404, 200));
    assert!(
        gone(&mut w, &format!("share-revoke-{}", one.id())),
        "there is nothing more to take"
    );
    assert!(w.says(&format!("share-device-{}", one.id())).contains("no access"));
    assert!(w.has(&format!("share-revoke-{}", two.id())));
}

pub fn off_and_stop() {
    let d = desk();
    let (a, ida) = d.shared("a.md", "apple");
    let (b, idb) = d.shared("b.md", "berry");
    d.set_clock(folio::host::now());
    let phone = d.device(&a);
    assert!(d.pair(&phone, &d.share.invite(&b, d.now()).unwrap()));
    let duty = Duty::taken(&d.share).unwrap();
    let helper = std::thread::spawn({
        let relay = d.relay.clone();
        move || tokio::runtime::Runtime::new().unwrap().block_on(serve(relay, duty))
    });
    let mut w = opened(&d, &a);
    let get = |id: &str| d.get(&phone, &format!("/documents/{id}")).0;
    w.press("share-turn-off");
    assert_eq!((get(&ida), get(&idb)), (404, 200), "only this document");
    assert!(w.says("share-others").contains("b.md"));
    w.press("share-turn-on");
    w.press("share-off-all");
    assert_eq!((get(&ida), get(&idb)), (404, 404));
    assert!(d.share.state().unwrap().documents.is_empty());
    helper.join().unwrap().unwrap();
    assert_eq!(d.share.helper().unwrap(), Helper::Stopped);
    // The same by its own button, with the document on again.
    w.press("share-turn-on");
    let duty = Duty::taken(&d.share).unwrap();
    let helper = std::thread::spawn({
        let relay = d.again();
        move || tokio::runtime::Runtime::new().unwrap().block_on(serve(relay, duty))
    });
    look(&mut w);
    w.press("share-stop");
    helper.join().unwrap().unwrap();
    assert!(d.share.state().unwrap().documents.is_empty());
    look(&mut w);
    assert!(w.says("share-helper").contains("not running"));
}

pub fn follows_the_command_line() {
    let d = desk();
    let doc = d.file("a.md", "apple");
    let mut w = opened(&d, &doc);
    assert!(w.has("share-turn-on"));
    // The binary would start a real helper: the same call as its command, with none.
    d.share.enable(&doc, NOW).unwrap();
    look(&mut w);
    assert!(w.has("share-turn-off") && w.has("share-on"));
    cli(&d, &["off", "a.md"]);
    look(&mut w);
    assert!(w.has("share-turn-on") && !w.has("share-on"));
}

pub fn closing_hides_the_code() {
    let d = desk();
    let doc = d.file("a.md", "apple");
    let mut w = opened(&d, &doc);
    w.press("share-turn-on");
    for close in 0..2 {
        w.press("share-invite");
        let code = code(&w);
        match close {
            0 => w.press("share-close"),
            _ => w.key(Key::Escape, false),
        }
        assert!(gone(&mut w, "share-panel"));
        w.press("share");
        assert!(!w.has("share-code"), "it is not shown again");
        assert!(!w.says("share-body").contains(&code));
        assert!(let_in(&d, &code).is_some(), "but it is still good");
    }
}
