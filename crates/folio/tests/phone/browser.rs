//! A real browser with the page in it, used with its own controls.

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::drive::{Drive, Limits, Turns};
use crate::relay_common::LONG;
use crate::site;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    Chromium,
    WebKit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Narrow,
    Wide,
}

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Engine::Chromium => "chromium",
            Engine::WebKit => "webkit",
        }
    }
}

impl Size {
    pub fn name(self) -> &'static str {
        match self {
            Size::Narrow => "narrow",
            Size::Wide => "wide",
        }
    }
}

/// Each browser is several processes, and a page that gets no time looks like one that is broken.
static TURNS: LazyLock<Turns> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    Turns::new((cores / 2).clamp(2, 16))
});

/// How long a page may take to see that its connection went. A way that is `silent` tells nobody: then
/// blindrelay's own check finds out (`HEARTBEAT_MS` and `CHECK_MS` in its client), which goes out every
/// 15 seconds and waits 10 for its answer. The rest is for a slow computer.
const UNSEEN: Duration = Duration::from_secs(15 + 10 + 20);

/// A browser. Each person in it has a storage and a network of their own.
#[derive(Clone)]
pub struct Browser {
    pub engine: Engine,
    drive: Arc<Mutex<Drive>>,
}

impl Browser {
    pub fn start(engine: Engine) -> Browser {
        let how = json!({ "engine": engine.name(), "launch": site::browsers()[engine.name()] });
        let turn = TURNS.take();
        let mut cmd = site::node();
        cmd.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/phone/drive.mjs"));
        cmd.arg(site::packages()).arg(how.to_string());
        let started = Drive::start(engine.name(), turn, cmd, Limits::default());
        let (drive, ready) = started.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(ready["ready"], engine.name(), "{ready}");
        println!("browser {} {}", engine.name(), ready["version"]);
        Browser {
            engine,
            drive: Arc::new(Mutex::new(drive)),
        }
    }

    /// Somebody new, with `url` open.
    pub fn person(&self, who: &str, size: Size, url: &str) -> Person {
        self.person_with(who, size, url, json!({}))
    }

    pub fn person_with(&self, who: &str, size: Size, url: &str, more: Value) -> Person {
        let p = Person {
            browser: self.clone(),
            who: who.into(),
            tab: "first".into(),
            size,
        };
        let mut open = json!({ "size": size.name(), "url": url });
        open.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        p.tell("open", open);
        p
    }
}

/// A person at one tab.
#[derive(Clone)]
pub struct Person {
    pub browser: Browser,
    pub who: String,
    pub tab: String,
    pub size: Size,
}

/// What a control is called on the page.
pub fn key(name: &str) -> String {
    format!("[data-key=\"{name}\"]")
}

/// `inside` of the block `id`.
pub fn block(id: &str, inside: &str) -> String {
    format!("[data-block=\"{id}\"] {inside}")
}

/// `inside` of the field `name`: `ask:<block>`, `own:<block>` or `reply:<thread>`.
pub fn field(name: &str, inside: &str) -> String {
    format!("[data-field=\"{name}\"] {inside}")
}

/// The words the person writes in the field `name`.
pub fn input(name: &str) -> String {
    field(name, "textarea")
}

impl Person {
    fn try_tell(&self, command: &str, with: Value) -> Result<Value, String> {
        let mut line = json!({ "command": command, "who": self.who, "tab": self.tab });
        line.as_object_mut().unwrap().extend(with.as_object().unwrap().clone());
        let mut drive = self.browser.drive.lock().unwrap_or_else(|e| e.into_inner());
        let mut got = drive.ask(&self.who, &format!("{command} {with}"), &line)?;
        match got.get("error") {
            Some(e) => Err(e.as_str().unwrap_or_default().to_string()),
            None => Ok(got["ok"].take()),
        }
    }

    pub fn tell(&self, command: &str, with: Value) -> Value {
        self.try_tell(command, with.clone()).unwrap_or_else(|e| {
            if self.browser.drive.lock().unwrap_or_else(|e| e.into_inner()).is_over() {
                // Nobody is there to say more, and this names the engine, the person and the act.
                panic!("{e}");
            }
            panic!(
                "{} {} {command} {with}: {e}\n{}",
                self.browser.engine.name(),
                self.who,
                self.about()
            )
        })
    }

    /// What a failed test says of the page.
    pub fn about(&self) -> String {
        let shot = self.shot("failed", true);
        let about = self
            .try_tell("about", json!({}))
            .unwrap_or_else(|e| json!({ "text": e }));
        let system = about["system"].as_array().map_or(String::new(), |lines| {
            let lines = lines.iter().map(|l| format!("\n  {}", l.as_str().unwrap_or_default()));
            format!("\nwhat macOS wrote down of WebKit:{}", lines.collect::<String>())
        });
        format!(
            "errors: {}\nconnections: {}\nthe route saw: {}\nthe page heard: {}\nthe worker: {}\nits install: {}{system}\n{}\non the page: {}",
            about["errors"],
            about["sockets"],
            about["route"],
            about["page"],
            about["worker"],
            about["install"],
            shot.display(),
            about["text"]
        )
    }

    /// The same person's other tab.
    pub fn other_tab(&self, name: &str, url: &str) -> Person {
        let p = Person {
            tab: name.into(),
            ..self.clone()
        };
        p.tell("tab", json!({ "url": url }));
        p
    }

    /// As a finger does on the narrow page, as a mouse on the wide one.
    pub fn press(&self, at: &str) {
        self.tell("press", json!({ "at": at, "touch": self.size == Size::Narrow }));
    }

    pub fn press_key(&self, name: &str) {
        self.press(&key(name));
    }

    pub fn fill(&self, at: &str, text: &str) {
        self.tell("fill", json!({ "at": at, "text": text }));
    }

    pub fn type_text(&self, text: &str) {
        self.tell("type", json!({ "text": text }));
    }

    /// Selects from the start of `from` to the end of `to` in `at`.
    pub fn select(&self, at: &str, from: &str, to: &str) -> String {
        let got = self.tell("select", json!({ "at": at, "from": from, "to": to }));
        got.as_str().unwrap().to_string()
    }

    /// Opens the field about words, writes `text` and sends it.
    pub fn ask_about(&self, at: &str, (from, to): (&str, &str), how: &str, name: &str, text: &str) {
        self.select(at, from, to);
        self.press_key(how);
        self.send(name, text);
    }

    /// Writes into the open field `name` and sends it.
    pub fn send(&self, name: &str, text: &str) {
        self.fill(&input(name), text);
        self.press(&field(name, &key("send")));
        self.no_more(&input(name));
    }

    pub fn choose(&self, block_id: &str, option: usize) {
        self.press(&block(block_id, &key(&format!("pick-{option}"))));
    }

    /// The input of the field is on the disk of this browser.
    pub fn written(&self, name: &str) {
        self.sees_state(&field(name, "[data-state=kept]"));
    }

    pub fn sees(&self, at: &str) {
        self.tell("wait", json!({ "at": at }));
    }

    pub fn sees_text(&self, at: &str, text: &str) {
        self.tell("wait", json!({ "at": at, "text": text }));
    }

    pub fn no_more(&self, at: &str) {
        self.tell("wait", json!({ "at": at, "state": "detached" }));
    }

    pub fn count(&self, at: &str) -> u64 {
        self.tell("count", json!({ "at": at })).as_u64().unwrap()
    }

    pub fn has(&self, at: &str) -> bool {
        self.count(at) > 0
    }

    fn string(&self, command: &str, with: Value) -> String {
        self.tell(command, with).as_str().unwrap_or_default().to_string()
    }

    pub fn text(&self, at: &str) -> String {
        self.string("text", json!({ "at": at }))
    }

    pub fn value(&self, at: &str) -> String {
        self.string("value", json!({ "at": at }))
    }

    pub fn attribute(&self, at: &str, name: &str) -> String {
        self.string("attribute", json!({ "at": at, "name": name }))
    }

    pub fn enabled(&self, at: &str) -> bool {
        self.tell("enabled", json!({ "at": at })).as_bool().unwrap()
    }

    pub fn top(&self, at: &str) -> f64 {
        self.tell("top", json!({ "at": at })).as_f64().unwrap()
    }

    pub fn scroll(&self, to: f64) -> f64 {
        self.tell("scroll", json!({ "to": to })).as_f64().unwrap()
    }

    pub fn measure(&self) -> Value {
        self.tell("measure", json!({}))
    }

    pub fn reload(&self) {
        self.tell("reload", json!({}));
    }

    /// `open`, `cut`, `silent`, `hold-calls` or `hold-answers`.
    pub fn route(&self, how: &str) {
        self.tell("route", json!({ "how": how }));
    }

    /// The `nth` connection from now on gets no answer; those before and after it do.
    pub fn no_answer_to(&self, nth: usize) {
        self.tell("unanswered", json!({ "nth": nth }));
    }

    /// folio gets the next act, and its answer does not come back until the route changes.
    pub fn hold_the_answer(&self) {
        self.tell("hold_next", json!({ "side": "answers" }));
    }

    /// The next act is written down as sent, and folio does not get it until the route changes.
    pub fn hold_the_act(&self) {
        self.tell("hold_next", json!({ "side": "calls" }));
    }

    /// Waits until the held side has something.
    pub fn held(&self) {
        self.tell("held", json!({}));
    }

    pub fn installed(&self) {
        self.tell("installed", json!({}));
    }

    pub fn online(&self) {
        self.sees_state("[data-key=link][data-state=online]");
    }

    pub fn offline(&self) {
        let at = format!("{}[data-state=offline]", key("link"));
        self.tell("wait", json!({ "at": at, "limit": UNSEEN.as_millis() as u64 }));
    }

    /// Something that says how it is, shown or not.
    pub fn sees_state(&self, at: &str) {
        self.tell("wait", json!({ "at": at, "state": "attached" }));
    }

    /// Everything the person did is with folio, and folio's answer is on the page.
    pub fn delivered(&self) {
        self.waiting(0);
        self.no_more(".unsent");
    }

    /// Their Done is with folio. The page shows a finished document as soon as the file is written;
    /// folio's log and its answer come after that.
    pub fn has_finished(&self) {
        self.sees_state("[data-key=holds][data-state=done]");
        self.delivered();
    }

    pub fn waiting(&self, n: usize) {
        self.sees_state(&format!("[data-key=link][data-waiting=\"{n}\"]"));
    }

    /// What this browser keeps, all of it.
    pub fn kept(&self) -> Value {
        self.tell("kept", json!({}))["databases"].clone()
    }

    /// Waits until `is` holds of what the browser keeps.
    pub fn keeps(&self, what: &str, is: impl Fn(&Value) -> bool) -> Value {
        let begun = Instant::now();
        loop {
            let kept = self.kept();
            if is(&kept) {
                return kept;
            }
            assert!(begun.elapsed() < LONG, "never {what}: {kept}");
        }
    }

    pub fn errors(&self) -> Vec<String> {
        serde_json::from_value(self.tell("errors", json!({}))).unwrap()
    }

    pub fn asked(&self) -> Vec<String> {
        serde_json::from_value(self.tell("asked", json!({}))).unwrap()
    }

    /// A picture beside the other outputs of the tests.
    pub fn shot(&self, name: &str, whole: bool) -> PathBuf {
        let dir = crate::service::kept().join("phone-pictures");
        std::fs::create_dir_all(&dir).unwrap();
        let engine = self.browser.engine.name();
        let to = dir.join(format!("{name}-{engine}-{}.png", self.size.name()));
        let _ = self.try_tell("shot", json!({ "to": to, "whole": whole }));
        to
    }
}
