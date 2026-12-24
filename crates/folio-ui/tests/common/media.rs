//! A window with code, diagrams and images whose work the test lets go itself, on a thread that
//! is not the window's; and image files in memory that write down every call.

#![allow(dead_code)]

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::thread::{ThreadId, current};

use crate::common::{Win, open_over};
use folio_core::{Document, Policy};
use folio_ui::{Host, ImageFile, ImageFiles, Job, Jobs, MemoryHost, Reason, Window};

/// A frame of a screen, in seconds.
pub const FRAME: f64 = 1.0 / 60.0;

/// Jobs that wait until the test lets them go.
#[derive(Default)]
pub struct Held {
    jobs: Mutex<VecDeque<Job>>,
    pub most: Mutex<usize>,
    pub started: Mutex<usize>,
    pub threads: Mutex<HashSet<ThreadId>>,
}

impl Jobs for Held {
    fn start(&self, job: Job) {
        let mut jobs = self.jobs.lock().unwrap();
        jobs.push_back(job);
        *self.started.lock().unwrap() += 1;
        let mut most = self.most.lock().unwrap();
        *most = (*most).max(jobs.len());
    }
}

impl Held {
    pub fn len(&self) -> usize {
        self.jobs.lock().unwrap().len()
    }

    pub fn started(&self) -> usize {
        *self.started.lock().unwrap()
    }

    /// Runs job `i` of those that wait to its end on another thread.
    pub fn go(&self, i: usize) {
        let job = self.jobs.lock().unwrap().remove(i).expect("no such job");
        let id = std::thread::Builder::new().stack_size(8 << 20).spawn(move || {
            job();
            current().id()
        });
        self.threads.lock().unwrap().insert(id.unwrap().join().unwrap());
    }
}

/// What the window asked about an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    Read(String),
    Stamp(String),
}

/// Image files in memory.
#[derive(Default)]
pub struct Files {
    pub files: Mutex<BTreeMap<String, ImageFile>>,
    pub asked: Mutex<Vec<Asked>>,
    pub threads: Mutex<HashSet<ThreadId>>,
}

impl Files {
    pub fn put(&self, name: &str, bytes: Vec<u8>, stamp: u64) {
        let file = ImageFile { bytes, stamp };
        self.files.lock().unwrap().insert(name.into(), file);
    }

    pub fn reads(&self) -> Vec<String> {
        let asked = self.asked.lock().unwrap();
        let read = |a: &Asked| match a {
            Asked::Read(n) => Some(n.clone()),
            Asked::Stamp(_) => None,
        };
        asked.iter().filter_map(read).collect()
    }
}

impl ImageFiles for Files {
    fn read(&self, address: &str, limit: u64) -> Result<ImageFile, Reason> {
        self.threads.lock().unwrap().insert(current().id());
        self.asked.lock().unwrap().push(Asked::Read(address.into()));
        let files = self.files.lock().unwrap();
        let file = files.get(address).ok_or(Reason::ImageMissing)?;
        match file.bytes.len() as u64 > limit {
            true => Err(Reason::ImageLarge),
            false => Ok(file.clone()),
        }
    }

    fn stamp(&self, address: &str) -> Option<u64> {
        self.threads.lock().unwrap().insert(current().id());
        self.asked.lock().unwrap().push(Asked::Stamp(address.into()));
        self.files.lock().unwrap().get(address).map(|f| f.stamp)
    }
}

/// A picture of `w` × `h` in one colour.
pub fn png(w: u32, h: u32, color: [u8; 3]) -> Vec<u8> {
    let [r, g, b] = color;
    rune::encode_png_rgba8(w, h, &[r, g, b, 255].repeat((w * h) as usize)).unwrap()
}

pub struct MediaWin {
    pub w: Win,
    pub held: Arc<Held>,
    pub files: Arc<Files>,
}

impl MediaWin {
    /// The window over `doc` with everything folio's file host has.
    pub fn over(doc: Document, size: (f32, f32), files: Files) -> MediaWin {
        let files = Arc::new(files);
        let host = MemoryHost::new(doc, Policy::standalone())
            .with_decision_parts()
            .with_navigation()
            .with_images(files.clone());
        MediaWin::with(host.clone(), host, size, files)
    }

    pub fn with(h: impl Host, host: MemoryHost, size: (f32, f32), files: Arc<Files>) -> MediaWin {
        let held = Arc::new(Held::default());
        let jobs = held.clone();
        let hold = move |w: Window| w.with_media_jobs(jobs);
        let w = open_over(h, host, Some(Box::new(hold)), size);
        let mut m = MediaWin { w, held, files };
        m.frames(3);
        m
    }

    /// Frames as a screen shows them.
    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.w.rt.frame(FRAME);
        }
    }

    /// Frames for so long that the page stands still.
    pub fn rest(&mut self) {
        self.frames(15);
    }

    /// Lets every job go until the window wants nothing more.
    pub fn all(&mut self) {
        self.rest();
        for _ in 0..200 {
            if self.held.len() == 0 {
                return self.rest();
            }
            while self.held.len() > 0 {
                self.held.go(0);
            }
            self.rest();
        }
        panic!("the work never ends");
    }

    /// The elements drawn now whose key starts with `start`.
    pub fn keys(&self, start: &str) -> Vec<String> {
        let els = self.w.rt.elements();
        els.into_iter()
            .filter_map(|e| e.key)
            .filter(|k| k.starts_with(start))
            .collect()
    }

    pub fn label(&self, key: &str) -> String {
        let els = self.w.rt.elements();
        let e = els.iter().find(|e| e.key.as_deref() == Some(key));
        let e = e.unwrap_or_else(|| panic!("no element `{key}`"));
        e.accessible_name
            .clone()
            .or_else(|| e.label.clone())
            .unwrap_or_default()
    }

    /// Presses a Copy button; the clipboard takes the text, and it is this one.
    pub fn copy(&mut self, key: &str) -> String {
        self.press(key);
        let request = self.w.rt.take_copy_request().expect("nothing was copied");
        let text = request.content().text().to_owned();
        let id = request.id().expect("nobody asks whether it was copied");
        assert!(self.w.rt.complete_copy(id, Ok(())));
        self.frames(2);
        text
    }

    /// A click on the element with the frames of a screen.
    pub fn press(&mut self, key: &str) {
        self.rest();
        let (x, y) = self.w.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.w.rt.pointer_move(x, y);
        self.w.rt.pointer_down(x, y);
        self.w.rt.pointer_up(x, y);
        self.rest();
    }

    /// The straight RGBA pixels of an element.
    pub fn pixels(&mut self, key: &str) -> Vec<u8> {
        self.w.rt.capture_subtree_pixels(key).unwrap().rgba().to_vec()
    }

    /// Turns the wheel by `dy` and shows one frame.
    pub fn wheel(&mut self, dy: f32) {
        let [x, y, w, h] = self.w.rect("page");
        self.w.rt.wheel(x + w / 2.0, y + h / 2.0, dy);
        self.frames(1);
    }

    /// Where the page is scrolled to.
    pub fn offset(&mut self) -> f32 {
        self.w.rt.scroll_offset_f64("page").map_or(0.0, |(_, y)| y as f32)
    }
}

impl Win {
    /// The quote of the open composer.
    pub fn quote(&self) -> Option<String> {
        self.rt.state.composer.as_ref().map(|c| c.anchor.quote.clone())
    }

    /// The words an element or its insides show.
    pub fn says(&self, key: &str) -> String {
        let els = self.rt.elements();
        let inside = els.iter().filter(|e| e.path.split('/').any(|p| p == key));
        inside.filter_map(|e| e.text.clone()).collect::<Vec<_>>().join("\n")
    }
}
