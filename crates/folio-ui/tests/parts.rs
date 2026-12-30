//! A host's own parts of the window (SPEC §7): each slot draws where it stands, and its presses,
//! keys, ticks and links reach the host.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::*;
use folio_core::{Block, Content, Policy};
use folio_ui::sample::design;
use folio_ui::{After, Completed, CompletionDesk, FileRef, Link, Look, MemoryHost, Parts, Window, sample, scroll_to};
use rune::{El, Key, KeyEvent, Mods, Tx, el, text};

/// What reached the host.
#[derive(Default)]
struct Log {
    said: Vec<String>,
    links: Vec<Link>,
    polls: usize,
}

/// A host's parts that say what was pressed.
#[derive(Clone, Default)]
struct Host {
    log: Rc<RefCell<Log>>,
}

impl Host {
    fn button(&self, key: &str, words: &str) -> El {
        let (log, key_s) = (self.log.clone(), key.to_owned());
        text(words)
            .key(key)
            .on_press(move |_: &mut Window| log.borrow_mut().said.push(key_s.clone()))
    }

    fn said(&self) -> Vec<String> {
        self.log.borrow().said.clone()
    }
}

impl Parts for Host {
    fn header(&self, _: &Window, _: Look) -> Option<El> {
        Some(self.button("host-header", "Черновик · r1"))
    }

    fn after_tldr(&self, _: &Window, _: Look) -> Option<El> {
        Some(self.button("host-after", "Картинки"))
    }

    fn side(&self, _: &Window, _: Look) -> Option<El> {
        let log = self.log.clone();
        let row = text("к блоку")
            .key("host-side-store")
            .on_press(move |_: &mut Window, tx: &mut Tx| {
                log.borrow_mut().said.push("side".into());
                scroll_to(tx, "store");
            });
        Some(rune::col().key("host-side").w(200.0).child(row))
    }

    fn under_block(&self, _: &Window, b: &Block, _: Look) -> Option<El> {
        (b.id == "store").then(|| self.button("host-under-store", "Прототип"))
    }

    fn action(&self, s: &Window, _: Look) -> Option<El> {
        let log = self.log.clone();
        let key = if s.snap.document.done() {
            "host-undo"
        } else {
            "host-accept"
        };
        Some(text(key).key(key).on_press(move |s: &mut Window| {
            log.borrow_mut().said.push(key.into());
            if s.snap.document.done() {
                s.op(folio_core::Kind::Reopen, None);
            } else {
                s.done();
            }
        }))
    }

    fn done_line(&self, _: &Window, _: Look) -> Option<String> {
        Some("Принят".into())
    }

    fn overlay(&self, _: &Window, _: Look) -> Option<El> {
        Some(el().key("host-overlay").size(10.0, 10.0))
    }

    fn on_key(&self, _: &mut Window, ev: &KeyEvent, _: &mut Tx) -> bool {
        let mine = ev.key == Key::Escape;
        if mine {
            self.log.borrow_mut().said.push("esc".into());
        }
        mine
    }

    fn open_link(&self, _: &mut Window, link: &Link, _: &mut Tx) -> bool {
        self.log.borrow_mut().links.push(link.clone());
        true
    }

    fn poll(&self, _: &mut Window, _: bool, _: &mut Tx) -> bool {
        self.log.borrow_mut().polls += 1;
        false
    }
}

/// The sample with a place in a file in the goal's words.
fn doc_with_a_place() -> folio_core::Document {
    let mut doc = sample::document();
    let goal = doc.blocks.iter_mut().find(|b| b.id == "goal").unwrap();
    goal.content = Content::Text {
        text: "Окно рисует блоки в src/x.rs:12 и `crates/y/z.rs`.".into(),
    };
    doc
}

#[test]
fn every_slot_draws_where_it_stands() {
    let host = Host::default();
    let w = with_parts(sample::document(), host.clone(), SIZE);
    for key in [
        "host-header",
        "host-after",
        "host-side",
        "host-under-store",
        "host-accept",
        "host-overlay",
    ] {
        assert!(w.has(key), "no `{key}`");
    }
    assert!(!w.has("done"), "folio's «Готово» stayed beside the host's action");
    assert!(w.has("remaining"), "folio's list of what holds Done went");
    assert!(
        w.top("host-header") < w.top("tldr"),
        "the header is not above the title"
    );
    assert!(w.top("tldr") < w.top("host-after") && w.top("host-after") < w.top("block-goal"));
    assert!(w.top("block-store") < w.top("host-under-store"));
    assert!(
        w.top("host-under-store") < w.top("thread-t0002"),
        "under the words, before the threads"
    );
    assert!(!w.has("host-under-goal"));
    assert!(host.log.borrow().polls > 0, "the host's poll is not called");
}

#[test]
fn presses_in_the_slots_reach_the_host() {
    let host = Host::default();
    let mut w = with_parts(sample::document(), host.clone(), SIZE);
    for key in ["host-header", "host-after", "host-under-store"] {
        w.press(key);
    }
    assert_eq!(host.said(), ["host-header", "host-after", "host-under-store"]);
    w.key(Key::Escape, Mods::default());
    assert_eq!(
        host.said().last().map(String::as_str),
        Some("esc"),
        "the host's key did not come"
    );
    // The host's action is Done here; after it, its own way back and its words.
    w.press("opt-r1-0");
    w.press("host-accept");
    assert!(w.host.document().done(), "the host's action did not reach folio");
    assert!(w.has("host-undo") && !w.has("reopen"), "folio's «Открыть снова» stayed");
    w.press("host-undo");
    assert!(!w.host.document().done());
}

#[test]
fn the_side_column_takes_the_page_to_a_block() {
    let host = Host::default();
    let mut w = with_parts(sample::document(), host.clone(), (980.0, 600.0));
    let before = w.top("block-store");
    assert!(before > 600.0, "the block is already in view: {before}");
    w.press("host-side-store");
    w.settle();
    assert_eq!(host.said(), ["side"]);
    let after = w.top("block-store");
    assert!(
        (0.0..600.0).contains(&after),
        "the page did not scroll to the block: {after}"
    );
}

#[test]
fn a_place_in_a_file_in_the_words_goes_to_the_hosts_link_hook() {
    let host = Host::default();
    let mut w = with_parts(doc_with_a_place(), host.clone(), SIZE);
    w.press("folio-path:src/x.rs:12");
    w.press("folio-path:crates/y/z.rs");
    let place = |path: &str, line| {
        Link::File(FileRef {
            path: path.into(),
            line,
            end: None,
        })
    };
    assert_eq!(
        host.log.borrow().links,
        [place("src/x.rs", Some(12)), place("crates/y/z.rs", None)]
    );
    assert!(w.rt.take_path_requests().is_empty(), "folio opened what the host took");
}

#[test]
fn standalone_a_place_in_a_file_opens_from_the_hosts_files_root() {
    let host = MemoryHost::new(doc_with_a_place(), Policy::standalone()).with_files_root("/work/repo");
    let mut w = open(host, None, SIZE);
    w.press("folio-path:src/x.rs:12");
    let opened: Vec<_> = w.rt.take_path_requests().into_iter().map(|r| r.path).collect();
    assert_eq!(opened, [std::path::PathBuf::from("/work/repo/src/x.rs")]);
}

/// A host that accepts the document its own way, as CM does.
#[derive(Clone, Default)]
struct Accepts {
    asked: Rc<RefCell<usize>>,
    fails: Rc<RefCell<Option<String>>>,
    host: Option<MemoryHost>,
}

impl Parts for Accepts {
    fn action(&self, s: &Window, look: Look) -> Option<El> {
        let ready = s.snap.readiness.ready();
        let b = folio_ui::look::done_button("Accept".to_owned(), ready, look);
        let b = b.on_press(|s: &mut Window, tx: &mut Tx| s.finish(tx));
        (!s.snap.document.done()).then(|| b.build(look.k).key("host-accept"))
    }

    fn done(&self, _: &mut Window) -> Option<Result<(), String>> {
        *self.asked.borrow_mut() += 1;
        if let Some(why) = &*self.fails.borrow() {
            return Some(Err(why.clone()));
        }
        // The host keeps the accepted document itself; no op of folio's window does it.
        let host = self.host.as_ref().unwrap();
        let mut d = host.document();
        d.meta.state = folio_core::DocState::Done;
        host.set_document(d);
        Some(Ok(()))
    }
}

#[derive(Default)]
struct Panel(std::sync::Mutex<Vec<Completed>>);

impl CompletionDesk for Panel {
    fn show(&self, what: Completed) {
        self.0.lock().unwrap().push(what);
    }
}

/// The button of the host and ⌘D are one way: the host answers, and its error stands at the button.
#[rstest::rstest]
fn accept_reaches_the_host_and_ends_the_window_only_when_it_went_through(#[values(false, true)] key: bool) {
    let panel = std::sync::Arc::new(Panel::default());
    let host = MemoryHost::new(design::ready(), Policy::cm().with_done_edits())
        .with_navigation()
        .with_completion(panel.clone());
    let parts = Accepts {
        host: Some(host.clone()),
        ..Accepts::default()
    };
    let mine = parts.clone();
    let mut w = open(host, Some(Box::new(move |w: Window| w.with_parts(mine))), SIZE);
    assert!(!w.has("done") && !w.has("done-tasks") && !w.has("agent-line"));
    let accept = |w: &mut Win| {
        match key {
            true => w.cmd(Key::Command('d')),
            false => w.press("host-accept"),
        }
        w.settle();
        w.rt.take_shell_request() == Some(rune::Shell::Close)
    };
    *parts.fails.borrow_mut() = Some("the board is not there".into());
    assert!(!accept(&mut w), "the window went with the error");
    assert_eq!(w.words("done-error"), "the board is not there");
    assert!(w.has("host-accept") && panel.0.lock().unwrap().is_empty());
    *parts.fails.borrow_mut() = None;
    assert!(accept(&mut w));
    assert_eq!(*parts.asked.borrow(), 2);
    assert!(w.host.applied().is_empty(), "folio's own op went beside the host's");
    // The way back opens the accepted document; it does not make a draft of it.
    let shown = panel.0.lock().unwrap();
    assert_eq!(shown.iter().map(|c| c.after).collect::<Vec<_>>(), [After::Open]);
    assert!(w.host.document().done() && !w.has("reopen"));
}
