//! A computer that shares documents, the real service with the page at its own address, and what
//! went by between them.

use std::path::Path;
use std::time::Instant;

use folio::host::share::helper::Link;
use folio::host::{self, DocFile};
use folio_core::{CharRange, Content, Document, Kind, Op, PartKind, PartRange, ThreadId};
use serde_json::Value;

use crate::browser::{Browser, Engine, Person, Size, key};
use crate::computer::{Computer, computer};
use crate::relay_common::LONG;
use crate::service::Service;
use crate::site;
use crate::wire::Wire;

pub struct World {
    pub computer: Computer,
    pub service: Service,
    pub wire: Wire,
    /// Where the page is.
    pub url: String,
}

/// The service with the page, and a watch before it.
pub fn served() -> (Service, Wire) {
    let app = format!("127.0.0.1={}", site::site().display());
    let service = Service::start(site::site(), &["--listen", "127.0.0.1:0", "--app", &app]);
    let wire = Wire::before(service.port);
    (service, wire)
}

/// A computer connected to a service that gives the page.
pub fn world() -> World {
    let (service, wire) = served();
    let computer = computer();
    computer.ok(&["address", &format!("ws://127.0.0.1:{}", wire.port)]);
    World {
        url: format!("http://127.0.0.1:{}/", wire.port),
        computer,
        service,
        wire,
    }
}

impl World {
    /// Writes a document and shares it.
    pub fn shared(&self, name: &str, text: &str) -> DocFile {
        let at = self.computer.at.path().join(name);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
        self.computer.ok(&["on", name]);
        self.computer.linked(Link::Connected);
        self.computer.at.doc(name)
    }

    /// The document's id for devices, which is also its address on the page.
    pub fn id(&self, doc: &DocFile) -> String {
        self.computer.share.state().unwrap().document(doc).unwrap().id.clone()
    }

    pub fn code(&self, name: &str) -> String {
        let i: Value = serde_json::from_str(&self.computer.ok(&["invite", name, "--json"])).unwrap();
        i["code"].as_str().unwrap().to_string()
    }

    /// Lets the person in to `name`, with the text of a code; the page then has the document.
    pub fn enter(&self, p: &Person, name: &str) {
        enter(p, &self.code(name));
    }

    /// Somebody in `b` who has just opened `name`.
    pub fn reader(&self, b: &Browser, who: &str, size: Size, name: &str) -> Person {
        let p = b.person(who, size, &self.url);
        self.enter(&p, name);
        p
    }
}

/// Lets the person in with a code: its document opens by itself.
pub fn enter(p: &Person, code: &str) {
    p.fill(&key("code"), code);
    p.press_key("enter");
    p.sees("main.reading [data-block]");
    p.online();
}

pub fn document(doc: &DocFile) -> Document {
    host::document(doc).unwrap()
}

pub fn agent(doc: &DocFile, kind: Kind) {
    host::apply(doc, Op::agent(kind), host::now()).unwrap();
}

/// What the person does in the window.
pub fn person(doc: &DocFile, kind: Kind) {
    host::apply(doc, Op::person(kind), host::now()).unwrap();
}

pub fn pick(block: &str, option: usize) -> Kind {
    Kind::Pick {
        block: block.into(),
        option,
        base: None,
    }
}

/// A question on the words `words` of a text, or on the whole block.
pub fn ask(doc: &DocFile, block: &str, words: Option<&str>, text: &str) -> Kind {
    let seen = document(doc).block(block).unwrap().text();
    Kind::Ask {
        thread: None,
        block: block.into(),
        range: words.map(|w| range(&seen, w)),
        text: text.into(),
        kind: Default::default(),
    }
}

pub fn answer(thread: u32, text: &str) -> Kind {
    Kind::Answer {
        thread: ThreadId::from_number(thread).unwrap(),
        to: None,
        text: text.into(),
    }
}

/// The agent writes `block` anew; `f` changes what it says.
pub fn revise(doc: &DocFile, block: &str, f: impl Fn(&mut Content)) {
    let now = document(doc);
    let b = now.block(block).unwrap();
    let mut content = b.content.clone();
    f(&mut content);
    let kind = Kind::Revise {
        block: block.into(),
        base: b.content_version(),
        content,
        depends_on: None,
        heading: None,
    };
    agent(doc, kind);
}

pub fn retext(doc: &DocFile, block: &str, from: &str, to: &str) {
    revise(doc, block, |c| match c {
        Content::Text { text } => {
            assert!(text.contains(from), "{text}");
            *text = text.replace(from, to);
        }
        Content::Decision(d) => {
            let all = std::iter::once(&mut d.question).chain(d.options.iter_mut().map(|o| &mut o.text));
            let mut found = 0;
            for t in all.filter(|t| t.contains(from)) {
                *t = t.replace(from, to);
                found += 1;
            }
            assert_eq!(found, 1, "«{from}» in {block}");
        }
    });
}

/// Characters of `words` in `text`.
pub fn range(text: &str, words: &str) -> CharRange {
    let at = text.find(words).unwrap_or_else(|| panic!("no «{words}» in {text}"));
    let start = text[..at].chars().count();
    CharRange {
        start,
        end: start + words.chars().count(),
    }
}

/// Words of a part of a decision, as the window names them.
pub fn part(doc: &DocFile, block: &str, kind: PartKind, option: Option<usize>, words: &str) -> PartRange {
    let doc = document(doc);
    let d = doc.block(block).unwrap().content.decision().unwrap().clone();
    let whole = CharRange { start: 0, end: 1 };
    let get = |range| match option {
        Some(i) => PartRange::of_option(&d, kind, i, range).unwrap(),
        None => PartRange::new(&d, kind, range).unwrap(),
    };
    let seen = get(whole).seen;
    get(range(&seen, words))
}

/// Everything that happened to the document, in its order.
pub fn events(doc: &DocFile) -> Vec<host::Event> {
    host::events_since(doc, None).0
}

/// What happened, by its names.
pub fn names(doc: &DocFile) -> Vec<String> {
    let name = |e: &host::Event| serde_json::to_value(e.event).unwrap().as_str().unwrap().to_string();
    events(doc).iter().map(name).collect()
}

pub fn read(doc: &DocFile) -> String {
    std::fs::read_to_string(&**doc as &Path).unwrap()
}

/// Waits until `is`, which another process or the page makes true.
pub fn until(what: &str, is: impl Fn() -> bool) {
    let begun = Instant::now();
    while !is() {
        assert!(begun.elapsed() < LONG, "never: {what}");
        std::thread::yield_now();
    }
}

/// Both engines, narrow and wide, at once, each with its own browser.
pub fn everywhere(f: impl Fn(&Browser, Size) + Sync) {
    let all = [Engine::Chromium, Engine::WebKit].map(|e| [(e, Size::Narrow), (e, Size::Wide)]);
    each(&all.concat(), |(e, size)| f(&Browser::start(e), size));
}

/// Both engines at once, for what does not depend on the width: narrow in one, wide in the other.
pub fn engines(f: impl Fn(&Browser, Size) + Sync) {
    each(
        &[(Engine::Chromium, Size::Wide), (Engine::WebKit, Size::Narrow)],
        |(e, size)| f(&Browser::start(e), size),
    );
}

/// `f` for every one of `all` at the same time.
pub fn each<T: Copy + Send>(all: &[T], f: impl Fn(T) + Sync) {
    std::thread::scope(|s| {
        for one in all {
            let (f, one) = (&f, *one);
            s.spawn(move || f(one));
        }
    });
}
