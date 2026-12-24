//! A system that writes down what it is asked, and a window over a real file with it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use folio::host::DocFile;
use folio::notifications::{Opener, Platform, Press, Pressed, Request, Router, WindowNotifications};
use folio::window::FileHost;
use folio_ui::{Lang, NotificationTrouble, Notify, Options, Window};
use rune::{App, Env, Runtime};

pub fn clock() -> i64 {
    1_000_000
}

#[derive(Default)]
pub struct Asked {
    pub requests: Vec<Request>,
    pub badges: Vec<usize>,
    pub fronts: usize,
    pressed: Option<Pressed>,
}

/// Clones are one system.
#[derive(Clone, Default)]
pub struct System(Arc<Mutex<Asked>>);

impl System {
    pub fn asked(&self) -> MutexGuard<'_, Asked> {
        self.0.lock().unwrap()
    }

    /// The person presses the notification `id`.
    pub fn press(&self, id: &str) {
        let pressed = self.asked().pressed.clone().expect("nobody listens for presses");
        pressed(press(id));
    }

    pub fn badge(&self) -> usize {
        self.asked().badges.last().copied().unwrap_or(0)
    }
}

pub fn press(id: &str) -> Press {
    Press {
        id: id.into(),
        token: None,
    }
}

impl Platform for System {
    fn begin(&self, pressed: Pressed, _: Notify) {
        self.asked().pressed = Some(pressed);
    }
    fn deliver(&self, r: &Request) {
        self.asked().requests.push(r.clone());
    }
    fn badge(&self, count: usize, _: bool) {
        self.asked().badges.push(count);
    }
    fn front(&self) {
        self.asked().fronts += 1;
    }
    fn trouble(&self) -> Option<NotificationTrouble> {
        None
    }
}

/// The documents somebody opened a window for.
#[derive(Clone, Default)]
pub struct Opened(Arc<Mutex<Vec<PathBuf>>>);

impl Opened {
    pub fn opener(&self) -> Opener {
        let all = self.0.clone();
        Arc::new(move |p: &Path| {
            all.lock().unwrap().push(p.to_path_buf());
            Ok(())
        })
    }

    pub fn all(&self) -> Vec<PathBuf> {
        self.0.lock().unwrap().clone()
    }

    pub fn router(&self, doc: &DocFile) -> Router {
        Router::new(doc.home(), self.opener(), clock)
    }
}

/// A window behind the others, over the file.
pub struct Win {
    pub rt: Runtime<Window>,
    pub desk: WindowNotifications,
}

impl Win {
    pub fn open(doc: &DocFile, system: &System, opened: &Opened) -> Win {
        let desk = WindowNotifications::new(doc, Arc::new(system.clone()), opened.opener(), clock);
        let host = FileHost::new(doc).with_notifications(Arc::new(desk.clone()));
        let options = Options {
            lang: Lang::En,
            ..Options::default()
        };
        let mut rt = App::new(folio_ui::spec())
            .on_focus(folio_ui::on_focus)
            .init(move || Window::with_clock(host, options, clock))
            .headless_runtime((900.0, 480.0), Env::new(true, 1.0));
        rt.window_focus(false);
        rt.frame(0.0);
        rt.frame(0.0);
        Win { rt, desk }
    }

    /// The window reads the file, and looks at what the others say.
    pub fn read(&mut self) {
        self.rt.update(|s, _| s.reload());
        self.look();
    }

    pub fn look(&mut self) {
        self.desk.look();
        self.rt.frame(0.0);
        self.rt.frame(0.0);
    }

    pub fn after(&mut self, seconds: f64) {
        self.rt.frame(seconds);
    }

    pub fn focused(&mut self) -> Option<String> {
        let mut out = None;
        self.rt.update(|_, tx| out = tx.focused().map(str::to_owned));
        out
    }

    pub fn shows(&self, key: &str) -> bool {
        let els = self.rt.elements();
        let rect = |k: &str| els.iter().find(|e| e.key.as_deref() == Some(k)).map(|e| e.rect);
        let (Some(page), Some(at)) = (rect("page"), rect(key)) else {
            return false;
        };
        at[1] >= page[1] - 1.0 && at[1] < page[1] + page[3]
    }
}
