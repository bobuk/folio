//! What is drawn.

use std::sync::Arc;

use folio::host::share::helper::{Duty, Link, Record};
use folio_ui::{
    Device, Helper, Host, Invitation, Lang, MemoryHost, Options, ShareAct, ShareDesk, ShareError, Sharing, Window,
};
use rune::{App, Env};

use super::controls::{code, opened};
use crate::relay_common::{NOW, desk};

/// Reads the QR code in a picture as a camera would.
fn scanned(rgba: &[u8], width: usize) -> String {
    let height = rgba.len() / 4 / width;
    let light = |x: usize, y: usize| rgba[(y * width + x) * 4];
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(width, height, light);
    let grids = img.detect_grids();
    assert_eq!(grids.len(), 1, "one code is found");
    grids[0].decode().unwrap().1
}

pub fn the_picture_is_the_code() {
    let d = desk();
    let doc = d.file("a.md", "apple");
    let mut w = opened(&d, &doc);
    w.press("share-turn-on");
    w.press("share-invite");
    let code = code(&w);
    let [_, _, width, height] = w.rect("share-qr");
    assert!((width - height).abs() < 0.1, "it is a square: {width} × {height}");
    let pixels = w.pixels("share-qr");
    assert_eq!(pixels.len(), width as usize * height as usize * 4);
    assert_eq!(scanned(&pixels, width as usize), code);
    // A reader of the screen hears what it is, not the secret.
    let label = w.element("share-qr").unwrap();
    assert!(!format!("{label:?}").contains(&code));
}

/// The helper's own words, one state after another.
pub fn every_state_is_told() {
    let d = desk();
    let (doc, _) = d.shared("a.md", "apple");
    let mut w = opened(&d, &doc);
    assert!(w.says("share-helper").contains("not running"));
    let duty = Duty::taken(&d.share).unwrap();
    let mut tell = |link, problem: Option<&str>| {
        let r = Record {
            pid: 1,
            link,
            problem: problem.map(String::from),
            ..Record::default()
        };
        duty.say(&r).unwrap();
        super::controls::look(&mut w);
        w.says("share-body")
    };
    assert!(tell(Link::Connecting, None).contains("is connecting"));
    assert!(tell(Link::Connected, None).contains("is connected"));
    assert!(tell(Link::Lost, None).contains("connection to the service is lost"));
    assert!(tell(Link::Connected, Some("the disk is full")).contains("the disk is full"));
    assert!(d.share.state().unwrap().documents.len() == 1 && NOW > 0);
}

/// A host of somebody else with a desk of its own.
struct Theirs {
    memory: MemoryHost,
    state: Sharing,
}

struct TheirDesk(Sharing);

impl ShareDesk for TheirDesk {
    fn state(&self) -> Result<Sharing, String> {
        Ok(self.0.clone())
    }
    fn act(&self, _: &ShareAct) -> Result<(), ShareError> {
        Err(ShareError::NoAddress)
    }
    fn invite(&self) -> Result<Invitation, ShareError> {
        Err(ShareError::Other("no".into()))
    }
}

impl Host for Theirs {
    fn snapshot(&self) -> folio_ui::Snapshot {
        self.memory.snapshot()
    }
    fn apply(&self, op: folio_core::Op) -> Result<folio_core::Changes, folio_core::Error> {
        self.memory.apply(op)
    }
    fn watch(&self, n: folio_ui::Notify) {
        self.memory.watch(n);
    }
    fn sharing(&self) -> Option<Arc<dyn ShareDesk>> {
        Some(Arc::new(TheirDesk(self.state.clone())))
    }
}

fn device(id: &str, connected: bool, here: bool, documents: usize) -> Device {
    Device {
        id: id.into(),
        name: "Phone".into(),
        kind: "phone".into(),
        connected,
        here,
        documents,
    }
}

fn says(lang: Lang, state: Sharing) -> String {
    let host = Theirs {
        memory: MemoryHost::new(folio_core::Document::default(), folio::host::POLICY),
        state,
    };
    let options = Options {
        lang,
        ..Options::default()
    };
    let mut rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(host, options, || NOW))
        .headless_runtime((980.0, 1200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|s, _| s.toggle_share());
    rt.frame(1.0);
    rt.frame(2.0);
    let els = rt.elements();
    let inside = els.iter().filter(|e| e.path.split('/').any(|p| p == "share-panel"));
    inside.filter_map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
}

fn sharing() -> Sharing {
    Sharing {
        address: Some("relay.example".into()),
        helper: Helper::Lost,
        on: true,
        devices: vec![
            device("aaaaaaaa11", true, true, 1),
            device("bbbbbbbb22", false, false, 2),
            device("cccccccc33", false, false, 0),
        ],
        others: vec!["b.md".into()],
        ..Sharing::default()
    }
}

pub fn in_the_persons_language() {
    let all = [
        (
            Lang::Ru,
            [
                "Связь с сервисом пропала",
                "Пригласить устройство",
                "доступа нет",
                "Остановить помощника",
            ],
        ),
        (
            Lang::En,
            [
                "connection to the service is lost",
                "Invite a device",
                "no access",
                "Stop the helper",
            ],
        ),
        (
            Lang::Uk,
            [
                "Зв'язок із сервісом зник",
                "Запросити пристрій",
                "доступу немає",
                "Зупинити помічника",
            ],
        ),
    ];
    for (lang, words) in all {
        let page = says(lang, sharing());
        for w in words {
            assert!(page.contains(w), "{lang:?}: no «{w}» in {page}");
        }
        assert!(!page.contains("share_"), "a word is missing: {page}");
    }
}

pub fn devices_of_one_name() {
    let page = says(Lang::En, sharing());
    for line in [
        "Phone (phone) · aaaaaaaa · connected",
        "Phone (phone) · bbbbbbbb · not connected · opens other documents",
        "Phone (phone) · cccccccc · no access",
    ] {
        assert!(page.contains(line), "{line} in {page}");
    }
}
