//! The window over a real file, with the work on code, diagrams and images done on other threads
//! when the test says so.

use std::sync::{Arc, Mutex};
use std::thread;

use folio::host::DocFile;
use folio::window::FileHost;
use folio_ui::{Host, Job, Jobs, Lang, Options, Window};
use rune::{App, ElementInfo, Env, Key, KeyEvent, Mods, Runtime};

const FRAME: f64 = 1.0 / 60.0;

/// Jobs that wait for [`Win::rest`].
#[derive(Default)]
struct Waiting(Mutex<Vec<Job>>);

impl Jobs for Waiting {
    fn start(&self, job: Job) {
        self.0.lock().unwrap().push(job);
    }
}

pub struct Win {
    pub rt: Runtime<Window>,
    jobs: Arc<Waiting>,
}

fn clock() -> i64 {
    1_000_000
}

impl Win {
    /// The window folio opens over `file`.
    pub fn of_file(file: &DocFile, size: (f32, f32)) -> Win {
        Win::open(FileHost::new(file), size)
    }

    pub fn open(host: impl Host, size: (f32, f32)) -> Win {
        let options = Options {
            lang: Lang::En,
            ..Options::default()
        };
        let jobs = Arc::new(Waiting::default());
        let theirs = jobs.clone();
        let rt = App::new(folio_ui::spec())
            .init(move || Window::with_clock(host, options, clock).with_media_jobs(theirs))
            .headless_runtime(size, Env::new(true, 1.0));
        let mut w = Win { rt, jobs };
        w.rest();
        w
    }

    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.rt.frame(FRAME);
        }
    }

    /// Frames until the page stands still and everything it needs is made.
    pub fn rest(&mut self) {
        for _ in 0..200 {
            self.frames(15);
            let jobs = std::mem::take(&mut *self.jobs.0.lock().unwrap());
            if jobs.is_empty() {
                return;
            }
            let run = |job: Job| thread::Builder::new().stack_size(8 << 20).spawn(job).unwrap();
            let threads: Vec<_> = jobs.into_iter().map(run).collect();
            threads.into_iter().for_each(|t| t.join().unwrap());
        }
        panic!("the work never ends");
    }

    pub fn element(&self, key: &str) -> Option<ElementInfo> {
        let els = self.rt.elements();
        els.into_iter().find(|e| e.key.as_deref() == Some(key))
    }

    pub fn has(&self, key: &str) -> bool {
        self.element(key).is_some()
    }

    pub fn rect(&self, key: &str) -> [f32; 4] {
        self.element(key).unwrap_or_else(|| panic!("no element `{key}`")).rect
    }

    /// The words an element or its insides show.
    pub fn says(&self, key: &str) -> String {
        let els = self.rt.elements();
        let inside = els.iter().filter(|e| e.path.split('/').any(|p| p == key));
        inside.filter_map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
    }

    pub fn pixels(&mut self, key: &str) -> Vec<u8> {
        self.rt.capture_subtree_pixels(key).unwrap().rgba().to_vec()
    }

    pub fn press(&mut self, key: &str) {
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.rest();
    }

    pub fn key(&mut self, key: Key, cmd: bool) {
        let mods = Mods { cmd, ..Mods::default() };
        self.rt.key(KeyEvent { key, mods });
        self.rest();
    }

    pub fn type_text(&mut self, words: &str) {
        self.key(Key::Text(words.into()), false);
    }

    /// Where byte `at` of the drawn text at `path` is, in the line whose middle is `y`.
    fn spot(&self, path: &str, [x, _, w, _]: [f32; 4], y: f32, at: usize) -> Option<(f32, f32)> {
        let mut hits = (0..w as usize * 2).map(|i| x + i as f32 / 2.0);
        let hit = |&px: &f32| self.rt.text_offset_at(path, px, y) == Some(at);
        Some((hits.find(hit)?, y))
    }

    /// Drags from the start of `from` to the end of `to` in the text under `key` that has both.
    pub fn select(&mut self, key: &str, from: &str, to: &str) {
        let a = self.ends(key, &[from, to]).0;
        let b = self.ends(key, &[to, from]).1;
        self.drag(a, b);
    }

    /// Drags from the start of the first words to the end of the last ones, each under its key.
    pub fn select_over(&mut self, from: (&str, &str), to: (&str, &str)) {
        let a = self.ends(from.0, &[from.1]).0;
        let b = self.ends(to.0, &[to.1]).1;
        self.drag(a, b);
    }

    /// Where the first of `words` begins and its last place ends in the text under `key` that has
    /// all of them.
    fn ends(&self, key: &str, words: &[&str]) -> ((f32, f32), (f32, f32)) {
        let els = self.rt.elements();
        let has = |e: &&ElementInfo| {
            let drawn = e.text.as_deref().unwrap_or("");
            e.path.split('/').any(|p| p == key) && words.iter().all(|w| drawn.contains(w))
        };
        let e = els
            .iter()
            .find(has)
            .unwrap_or_else(|| panic!("no «{words:?}» in {key}"));
        let drawn = e.text.as_deref().unwrap();
        let find = |at: usize| {
            let [_, y, _, h] = e.rect;
            let mut lines = (0..h as usize / 4).map(|i| y + 2.0 + i as f32 * 4.0);
            let found = lines.find_map(|y| self.spot(&e.path, e.rect, y, at));
            found.unwrap_or_else(|| panic!("byte {at} of {key} is not on the page"))
        };
        let from = drawn.find(words[0]).unwrap();
        let to = drawn.rfind(words[0]).unwrap() + words[0].len();
        (find(from), find(to))
    }

    fn drag(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.rt.pointer_move(a.0, a.1);
        self.rt.pointer_down(a.0, a.1);
        for i in 1..=4 {
            let k = i as f32 / 4.0;
            self.rt.pointer_move(a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
            self.frames(1);
        }
        self.rt.pointer_up(b.0, b.1);
        self.rest();
    }

    pub fn offset(&mut self) -> f64 {
        self.rt.scroll_offset_f64("page").map_or(0.0, |(_, y)| y)
    }
}
