//! A computer and pages that talk through the service.

use blindrelay::pairing::PairingCode;
use folio::host::events_since;
use folio::host::share::helper::Link;
use serde_json::json;
use tempfile::TempDir;

use crate::computer::{Computer, computer, kill};
use crate::page::{self, Page};
use crate::service::Service;
use crate::wire::Wire;

const TITLE: &str = "sentinel-title-kestrel";
const TEXT: &str = "sentinel-text-marmot";
const QUESTION: &str = "sentinel-question-otter";
const ANSWER: &str = "sentinel-answer-badger";
const FILE: &str = "sentinel-file-heron.md";

/// A computer that shares [`FILE`] through a service with a watch before it.
struct Way {
    computer: Computer,
    service: Service,
    wire: Wire,
    page: Page,
    _site: TempDir,
}

fn way() -> Way {
    let site = tempfile::tempdir().unwrap();
    page::build(site.path());
    let app = format!("127.0.0.1={}", site.path().display());
    let service = Service::start(site.path(), &["--listen", "127.0.0.1:0", "--app", &app]);
    let wire = Wire::before(service.port);
    let computer = computer();
    let text = format!("---\nfolio: 1\ntitle: {TITLE}\n---\n\n## Goal {{#goal}}\n\nThe {TEXT} sleeps.\n");
    std::fs::write(computer.at.path().join(FILE), text).unwrap();
    computer.ok(&["address", &format!("ws://127.0.0.1:{}", wire.port)]);
    computer.ok(&["on", FILE]);
    computer.linked(Link::Connected);
    let page = Page::open(&format!("http://127.0.0.1:{}/", wire.port));
    Way {
        computer,
        service,
        wire,
        page,
        _site: site,
    }
}

/// Reads the QR code that a command printed, as a camera would read it from the terminal.
pub fn scanned(out: &str) -> String {
    const SIDE: usize = 4;
    let lines = out
        .lines()
        .filter_map(|l| l.strip_prefix("\x1b[30;107m")?.strip_suffix("\x1b[0m"));
    let rows: Vec<Vec<char>> = lines.map(|l| l.chars().collect()).collect();
    let dark = |x: usize, y: usize| match rows[y / 2][x] {
        '█' => true,
        '▀' => y.is_multiple_of(2),
        '▄' => !y.is_multiple_of(2),
        _ => false,
    };
    let (width, height) = (rows[0].len() * SIDE, rows.len() * 2 * SIDE);
    let light = |x: usize, y: usize| if dark(x / SIDE, y / SIDE) { 0 } else { 255 };
    let mut picture = rqrr::PreparedImage::prepare_from_greyscale(width, height, light);
    let codes = picture.detect_grids();
    assert_eq!(codes.len(), 1, "one code is found");
    codes[0].decode().unwrap().1
}

/// The whole code as the text a person would copy.
pub fn copied(out: &str) -> &str {
    out.lines()
        .find(|l| l.starts_with("folio1:"))
        .expect("the code is there as text")
}

pub fn sealed() {
    let mut w = way();
    let first = w.computer.ok(&["invite", FILE]);
    let first = scanned(&first);
    let (one, one_id) = w.page.pair("one", &first);
    let second = w.computer.ok(&["invite", FILE]);
    let second = copied(&second).to_string();
    let (two, two_id) = w.page.pair("two", &second);
    assert_ne!(first, second);
    assert_ne!(one_id, two_id);
    assert!(w.page.connect("one") && w.page.connect("two"));

    let list = w.page.get("one", "/documents");
    assert_eq!(list["documents"][0]["title"], TITLE);
    let at = format!("/documents/{}", list["documents"][0]["id"].as_str().unwrap());
    let seen = w.page.get("two", &at);
    assert!(seen["document"]["blocks"].to_string().contains(TEXT), "{seen}");

    let op = json!({ "do": "ask", "block": "goal", "text": QUESTION });
    let body = json!({ "action": "ask-0001", "op": op });
    let (status, done) = w.page.call("one", "POST", &format!("{at}/actions"), Some(body));
    assert_eq!((status, &done["changed"]), (200, &json!(true)), "{done}");
    let pending = w.computer.run(&["pending", FILE, "--json"]).out;
    assert!(pending.contains(QUESTION), "{pending}");

    // The other page waits while the computer answers.
    let seen = w.page.get("two", &at);
    let wait = json!({ "after": seen["version"] });
    w.page.ask("two", "GET", &format!("{at}/changes"), Some(wait));
    let to = done["events"][0]["message"].as_str().unwrap();
    let answered = w.computer.run(&["answer", FILE, "--to", to, ANSWER]);
    assert_eq!(answered.code, 0, "{}", answered.err);
    let (status, new) = w.page.answer();
    assert_eq!(status, 200, "{new}");
    assert_ne!(new["version"], seen["version"]);
    assert!(new["document"]["threads"].to_string().contains(ANSWER), "{new}");

    // Now what the service has seen of all this.
    let keys = w.computer.share.state().unwrap().keys().unwrap();
    let mut wire = w.wire.seen();
    assert!(wire.frames > 20, "the watch saw the talk: {} frames", wire.frames);
    let routed = blindrelay::keys::device_id(&keys.public);
    let page = b"folio: the page of the relay tests";
    assert!(wire.has(page), "the service gave the page");
    assert!(wire.has(routed.as_bytes()), "the service knows where it routes to");
    let log = w.service.log();
    assert!(log.contains("listening on"), "{log}");
    wire.bytes.extend_from_slice(log.as_bytes());

    let codes = [&first, &second].map(|c| PairingCode::parse("folio1", c).unwrap());
    let mut secrets: Vec<(&str, &[u8])> = vec![
        ("the title", TITLE.as_bytes()),
        ("the text", TEXT.as_bytes()),
        ("the question", QUESTION.as_bytes()),
        ("the answer", ANSWER.as_bytes()),
        ("the name of the file", FILE.as_bytes()),
        ("the key of the computer", &keys.private),
        ("the key of a page", &one),
        ("the key of the other page", &two),
        ("a code", first.trim_start_matches("folio1:").as_bytes()),
        ("the other code", second.trim_start_matches("folio1:").as_bytes()),
    ];
    for c in &codes {
        secrets.push(("the secret of a code", &c.secret));
        secrets.push(("the offer of a code", &c.offer));
    }
    let open = secrets.iter().filter(|(_, s)| wire.has(s)).map(|(n, _)| *n);
    assert_eq!(open.collect::<Vec<_>>(), [""; 0], "the service can read these");
}

pub fn away() {
    let mut w = way();
    let code = w.computer.ok(&["invite", FILE, "--json"]);
    let code: serde_json::Value = serde_json::from_str(&code).unwrap();
    w.page.pair("one", code["code"].as_str().unwrap());
    assert!(w.page.connect("one"));
    let list = w.page.get("one", "/documents");
    let at = format!("/documents/{}", list["documents"][0]["id"].as_str().unwrap());
    let doc = w.computer.at.doc(FILE);

    kill(w.computer.record().unwrap().pid);
    w.computer.stopped();
    let op = json!({ "do": "ask", "block": "goal", "text": QUESTION });
    let body = json!({ "action": "ask-0001", "op": op });
    let actions = format!("{at}/actions");
    let (status, lost) = w.page.call("one", "POST", &actions, Some(body.clone()));
    assert_eq!(status, 0, "nobody was there: {lost}");
    assert!(!w.page.connect("one"), "nobody is there");

    w.computer.share.ensure().unwrap();
    w.computer.linked(Link::Connected);
    assert!(w.page.connect("one"));
    // Calls of a session come in the order they were sent, so whatever the service had kept for the
    // computer would be here before the answers to these.
    let (status, none) = w.page.call("one", "GET", &format!("{actions}/ask-0001"), None);
    assert_eq!((status, &none["rule"]), (404, &json!("no_action")));
    assert_eq!(w.page.get("one", &at)["document"]["threads"], json!([]));
    assert!(events_since(&doc, None).0.is_empty());

    // The page has it still, and sends it when it wants.
    let (status, done) = w.page.call("one", "POST", &actions, Some(body));
    assert_eq!((status, &done["changed"]), (200, &json!(true)));
    assert_eq!(events_since(&doc, None).0.len(), 1);
}
