//! Code in colour, diagrams and images in the words (SPEC §7), for a host that turns them on
//! ([`crate::Host::code_media`], [`crate::Host::image_files`]). The window draws the text and
//! places for the rest at once; what is on the page, and a little around it, is made on other
//! threads ([`schedule`]) and shown when the page stands still. Nothing of it goes into the
//! document.

mod actions;
pub(crate) mod code;
mod frame;
pub(crate) mod image;
pub(crate) mod mermaid;
pub(crate) mod schedule;
mod words;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use rune::Pixels;
use rune_kit::ImageZoom;
use rune_kit::syntax::Highlight;

pub(crate) use frame::{Spot, overlay};
use image::ImageFiles;
use mermaid::Palette;
use schedule::{Jobs, Limits, Made as _, Schedule, Threads, Work};
use words::Parsed;
pub(crate) use words::{Words, draw};

use crate::host::Host;
use crate::look::Look;

/// What is made at once and kept (docs/format.md names these).
pub const LIMITS: Limits = Limits {
    running: 3,
    queued: 48,
    kept: 256,
    bytes: 128 << 20,
};
/// Points above and below the page where things are made before the person comes to them.
pub const MARGIN: f32 = 600.0;
/// The page stands still when nothing scrolled it for so long, in seconds.
const STILL: f64 = 0.15;
/// How often the files of the images near the page are asked whether they changed, in seconds.
const AGAIN: f64 = 2.0;
/// Pictures are made for a column whose width is a multiple of so many pixels.
const STEP: u32 = 64;

/// Why a diagram or an image is not drawn; the window says it in the person's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// An address on the network: nothing is asked there.
    ImageNetwork,
    /// An address with another scheme (`data:`, `file:`).
    ImageScheme,
    /// A file outside the project of the document.
    ImageOutside,
    ImageMissing,
    ImageBroken,
    ImageLarge,
    ImageKind,
    DiagramKind,
    DiagramWrong,
    DiagramLarge,
    /// A label has letters the font of the diagrams does not have.
    DiagramLetters,
}

impl Reason {
    pub const ALL: [Reason; 11] = [
        Reason::ImageNetwork,
        Reason::ImageScheme,
        Reason::ImageOutside,
        Reason::ImageMissing,
        Reason::ImageBroken,
        Reason::ImageLarge,
        Reason::ImageKind,
        Reason::DiagramKind,
        Reason::DiagramWrong,
        Reason::DiagramLarge,
        Reason::DiagramLetters,
    ];

    /// The key of its words in [`crate::texts`].
    pub fn key(self) -> &'static str {
        match self {
            Reason::ImageNetwork => "image_network",
            Reason::ImageScheme => "image_scheme",
            Reason::ImageOutside => "image_outside",
            Reason::ImageMissing => "image_missing",
            Reason::ImageBroken => "image_broken",
            Reason::ImageLarge => "image_large",
            Reason::ImageKind => "image_kind",
            Reason::DiagramKind => "diagram_kind",
            Reason::DiagramWrong => "diagram_wrong",
            Reason::DiagramLarge => "diagram_large",
            Reason::DiagramLetters => "diagram_letters",
        }
    }
}

/// A picture ready to draw.
#[derive(Clone)]
pub(crate) struct Picture {
    pub pixels: Pixels,
    /// Its own size in points; the pixels may be fewer.
    pub size: [f32; 2],
    pub bytes: usize,
    /// More pixels would show nothing more.
    pub whole: bool,
    /// What it shows, in words, when its source says so.
    pub said: String,
    /// One for each picture that was made: a copy of it shows the same.
    pub made: Arc<()>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture {:?} of {:?}", self.pixels.size(), self.size)
    }
}

/// What is made, by its contents: two blocks with one diagram share its picture.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Source {
    /// A lexer and code.
    Code(&'static str, Arc<str>),
    Diagram(Arc<str>),
    /// An address.
    Image(Arc<str>),
    /// A diagram or an image for the whole window.
    Full(Box<Source>),
}

impl Source {
    /// It is made from a file, which may change.
    fn has_file(&self) -> bool {
        match self {
            Source::Image(_) => true,
            Source::Full(of) => of.has_file(),
            Source::Code(..) | Source::Diagram(_) => false,
        }
    }
}

/// How it is made: another variant is another result in the same place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Variant {
    palette: Option<Palette>,
    width: u32,
    /// Which time the files are looked at.
    round: u64,
}

pub(crate) enum Made {
    Code(Vec<Highlight>),
    Picture {
        picture: Result<Picture, Reason>,
        /// The image's file as it was read; `None` when there was none, and for a diagram.
        stamp: Option<u64>,
        /// The width it was made for.
        width: u32,
    },
    Broken,
}

impl schedule::Made for Made {
    fn bytes(&self) -> usize {
        match self {
            Made::Code(h) => h.len() * size_of::<Highlight>(),
            Made::Picture { picture: Ok(p), .. } => p.bytes,
            _ => 0,
        }
    }

    fn broken() -> Made {
        Made::Broken
    }

    fn same(&self, old: &Made) -> bool {
        match (self, old) {
            (Made::Broken, Made::Broken) => true,
            (
                Made::Picture {
                    picture: a, stamp: now, ..
                },
                Made::Picture {
                    picture: b, stamp: was, ..
                },
            ) => match (a, b) {
                (Ok(a), Ok(b)) => Arc::ptr_eq(&a.made, &b.made),
                // Of another file it is another one: the open picture closes by it.
                (Err(a), Err(b)) => a == b && now == was,
                _ => false,
            },
            _ => false,
        }
    }
}

/// The picture open over the window.
pub(crate) struct Zoomed {
    /// The element it was opened from; it gets the focus back.
    pub from: String,
    pub source: Source,
    pub label: String,
}

/// The work on code, diagrams and images: jobs that run, jobs that wait, results kept and their
/// bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaWork {
    pub running: usize,
    pub waiting: usize,
    pub kept: usize,
    pub bytes: usize,
}

/// What the window knows about its code, diagrams and images.
pub(crate) struct Media {
    /// The host turned them on.
    pub on: bool,
    pub files: Option<Arc<dyn ImageFiles>>,
    schedule: RefCell<Schedule<Source, Variant, Made>>,
    /// What the last view drew, in the order of the page: the element's key and what it shows.
    drawn: RefCell<Vec<(String, Source)>>,
    /// What is in each text of the view, and in those of the view before that this one has not
    /// drawn yet.
    texts: RefCell<HashMap<String, Rc<Parsed>>>,
    texts_before: RefCell<HashMap<String, Rc<Parsed>>>,
    /// Another number for another look.
    look: Cell<u64>,
    /// The elements near the page, and those on it.
    near: HashSet<String>,
    seen: HashSet<String>,
    /// The colours and the width in pixels of the last view; no width before the first layout.
    palette: Cell<Option<Palette>>,
    width: Cell<Option<u32>>,
    round: u64,
    /// When the files are looked at next.
    again: f64,
    /// The sizes of pictures once made: their places keep them.
    sizes: RefCell<HashMap<Source, [f32; 2]>>,
    /// Something came near the page or left it.
    moved: bool,
    /// When the page scrolled last.
    scrolled: f64,
    /// The element whose source was copied, and until when it says so.
    pub copied: Option<(String, f64)>,
    pub open: Option<Zoomed>,
    pub zoom: ImageZoom,
}

impl Media {
    pub fn new(on: bool, files: Option<Arc<dyn ImageFiles>>) -> Media {
        Media {
            on,
            files,
            schedule: RefCell::new(Schedule::new(LIMITS, Arc::new(Threads))),
            drawn: RefCell::default(),
            texts: RefCell::default(),
            texts_before: RefCell::default(),
            look: Cell::new(0),
            near: HashSet::new(),
            seen: HashSet::new(),
            palette: Cell::new(None),
            width: Cell::new(None),
            round: 0,
            again: 0.0,
            sizes: RefCell::default(),
            moved: false,
            scrolled: f64::NEG_INFINITY,
            copied: None,
            open: None,
            zoom: ImageZoom::new(),
        }
    }

    /// What `host` wants of it.
    pub fn of(host: &impl Host) -> Media {
        let on = host.code_media();
        Media::new(on, host.image_files().filter(|_| on))
    }

    pub fn wake_with(&mut self, wake: rune::Waker) {
        self.schedule.get_mut().wake_with(Arc::new(move || wake()));
    }

    pub fn run_with(&mut self, jobs: Arc<dyn Jobs>) {
        self.schedule.get_mut().run_with(jobs);
    }

    /// Before a view: its colours, and the width of its column in points.
    pub fn begin(&self, look: Look, column: Option<f32>, scale: f32) {
        self.drawn.borrow_mut().clear();
        self.texts_before.replace(self.texts.take());
        let mut h = DefaultHasher::new();
        format!("{look:?}").hash(&mut h);
        self.look.set(h.finish());
        self.palette.set(Some(Palette::of(look)));
        let wide = |w: f32| ((w * scale.max(1.0)).ceil() as u32).div_ceil(STEP).max(1) * STEP;
        self.width.set(column.filter(|w| *w > 0.0).map(wide));
    }

    /// The view draws `source` in the element `key`.
    fn draws(&self, key: &str, source: &Source) {
        self.drawn.borrow_mut().push((key.to_owned(), source.clone()));
    }

    /// The last result for `source`.
    fn made(&self, source: &Source) -> Option<Arc<Made>> {
        self.schedule.borrow().get(source).map(|(_, m)| m.clone())
    }

    /// The number of that result.
    fn shown(&self, source: &Source) -> Option<u64> {
        self.schedule.borrow().shown(source)
    }

    /// The size a picture has once it is made, when it was made before.
    fn size(&self, source: &Source) -> Option<[f32; 2]> {
        self.sizes.borrow().get(source).copied()
    }

    /// Asks for what is needed now: the open picture, then what is on the page from its top, then
    /// what is near it, the nearest first.
    pub fn ask(&self) {
        let (Some(width), palette) = (self.width.get(), self.palette.get()) else {
            return;
        };
        let drawn = self.drawn.borrow();
        let on_page = |i: usize| self.seen.contains(&drawn[i].0);
        let first = (0..drawn.len()).find(|&i| on_page(i));
        let last = (0..drawn.len()).rfind(|&i| on_page(i));
        // The number of things between this one and the page.
        let far = |i: usize| match (first, last) {
            (Some(a), _) if i < a => a - i,
            (_, Some(b)) if i > b => i - b,
            _ => 0,
        };
        let mut wanted: Vec<usize> = (0..drawn.len()).filter(|&i| self.near.contains(&drawn[i].0)).collect();
        wanted.sort_by_key(|&i| (!on_page(i), far(i), i));
        let open = self.open.iter().map(|o| Source::Full(Box::new(o.source.clone())));
        let wanted = open.chain(wanted.into_iter().map(|i| drawn[i].1.clone()));
        let variant = |s: &Source| match s {
            Source::Code(..) => Variant::default(),
            Source::Diagram(_) => Variant {
                palette,
                width,
                round: 0,
            },
            Source::Image(_) => Variant {
                palette: None,
                width,
                round: self.round,
            },
            Source::Full(of) => Variant {
                palette: palette.filter(|_| matches!(**of, Source::Diagram(_))),
                width: image::MAX_SIDE,
                round: if of.has_file() { self.round } else { 0 },
            },
        };
        let mut had = HashSet::new();
        let needs = wanted.filter(|s| had.insert(s.clone()));
        let (needs, was): (Vec<_>, HashMap<Source, Arc<Made>>) = {
            let schedule = self.schedule.borrow();
            // A file that is being read is asked about again when that is done and shown, not read
            // twice.
            let now = |s: &Source| {
                let v = variant(s);
                let same = |r: &Variant| s.has_file() && r.width == v.width;
                schedule.coming(s, same).copied().unwrap_or(v)
            };
            let needs: Vec<_> = needs.map(|s| (now(&s), s)).map(|(v, s)| (s, v)).collect();
            let images = needs.iter().filter(|(s, _)| s.has_file());
            let was = images.filter_map(|(s, _)| Some((s.clone(), schedule.latest(s)?)));
            let was = was.collect();
            (needs, was)
        };
        let files = &self.files;
        self.schedule
            .borrow_mut()
            .need(needs, |s, v| work(s, *v, files.clone(), was.get(s).cloned()));
    }

    /// An element came near the page or on it, or went.
    fn crossed(&mut self, key: &str, page: bool, inside: bool) {
        let set = if page { &mut self.seen } else { &mut self.near };
        self.moved |= match inside {
            true => set.insert(key.to_owned()),
            false => set.remove(key),
        };
    }

    /// The page scrolled at `now`.
    pub fn scrolled(&mut self, now: f64) {
        self.scrolled = now;
    }

    pub fn work(&self) -> MediaWork {
        let schedule = self.schedule.borrow();
        let [running, waiting, kept] = schedule.counts();
        MediaWork {
            running,
            waiting,
            kept,
            bytes: schedule.bytes(),
        }
    }

    /// The document was read again: its images may be other ones.
    pub fn look_again(&mut self) {
        self.round += 1;
    }

    /// Takes what was made and asks for what is needed. Says whether the page must be drawn again
    /// and whether there is something to [`Media::show`]; `wait` gets the seconds after which to
    /// come back.
    pub fn poll(&mut self, now: f64, mut wait: impl FnMut(f64)) -> [bool; 2] {
        if !self.on {
            return [false; 2];
        }
        let came = self.schedule.get_mut().take();
        let mut ask = came || std::mem::take(&mut self.moved);
        if self.shows_files() {
            if now >= self.again {
                self.again = now + AGAIN;
                self.round += 1;
                ask = true;
            }
            wait(self.again - now);
        }
        if ask {
            self.ask();
        }
        let draw = self.copied.take_if(|(_, until)| now >= *until).is_some();
        if let Some((_, until)) = &self.copied {
            wait(until - now);
        }
        let still = now - self.scrolled;
        // An error that only got a newer round is not ready: it may close the open picture too.
        let ready = self.schedule.get_mut().ready() || self.lost();
        if ready && still < STILL {
            wait(STILL - still);
        }
        [draw, ready && still >= STILL]
    }

    /// An image is open or near the page.
    fn shows_files(&self) -> bool {
        let drawn = self.drawn.borrow();
        let mut near = drawn.iter().filter(|(key, _)| self.near.contains(key));
        near.any(|(_, s)| s.has_file()) || self.open.as_ref().is_some_and(|o| o.source.has_file())
    }

    /// The picture for the whole window; the one of the page until that is made, or while that one
    /// is of an older file or theme. None when the file that is there now gives no picture.
    pub fn opened(&self) -> Option<Picture> {
        let open = self.open.as_ref()?;
        let schedule = self.schedule.borrow();
        let made = |source: &Source| match schedule.get(source).map(|(v, m)| (*v, &**m)) {
            Some((v, Made::Picture { picture, stamp, .. })) => Some((v, *stamp, picture.clone())),
            _ => None,
        };
        let small = made(&open.source).and_then(|(v, stamp, p)| Some((v, stamp, p.ok()?)));
        let Some((v, stamp, full)) = made(&Source::Full(Box::new(open.source.clone()))) else {
            return small.map(|(.., p)| p);
        };
        let Some((now, file, small)) = small else {
            return full.ok();
        };
        match full {
            Ok(_) if v.palette != now.palette && now.palette == self.palette.get() => Some(small),
            Ok(_) if stamp != file && v.round < now.round => Some(small),
            Ok(full) => Some(full),
            // In one round too: the same error of a later round is not shown again.
            Err(_) if stamp != file && v.round >= now.round => None,
            Err(_) => Some(small),
        }
    }

    /// The open picture was made and there is none to show any more: its file is gone or damaged.
    fn lost(&self) -> bool {
        let made = |o: &Zoomed| self.made(&Source::Full(Box::new(o.source.clone()))).is_some();
        self.open.as_ref().is_some_and(made) && self.opened().is_none()
    }

    /// Lets the view have what was made, and closes the open picture that is lost. True when there
    /// was any.
    fn show(&mut self) -> bool {
        if !self.schedule.get_mut().show() && !self.lost() {
            return false;
        }
        let schedule = self.schedule.get_mut();
        let sizes = self.sizes.get_mut();
        // Sizes of what left the document long ago.
        if sizes.len() > 4096 {
            sizes.clear();
        }
        for (_, s) in self.drawn.get_mut() {
            if let Some((_, m)) = schedule.get(s)
                && let Made::Picture { picture: Ok(p), .. } = &**m
            {
                sizes.insert(s.clone(), p.size);
            }
        }
        // The page under it says why.
        if self.lost() {
            self.open = None;
            self.zoom.reset();
        }
        true
    }
}

/// The work that makes `s`; `was` is the last result for it when it is made from a file: a file
/// that is as it was is not read again.
fn work(s: &Source, v: Variant, files: Option<Arc<dyn ImageFiles>>, was: Option<Arc<Made>>) -> Work<Made> {
    let s = s.clone();
    Box::new(move || make(&s, v, files.as_deref(), was.as_deref()))
}

fn make(s: &Source, v: Variant, files: Option<&dyn ImageFiles>, was: Option<&Made>) -> Made {
    let picture = |picture, stamp| Made::Picture {
        picture,
        stamp,
        width: v.width,
    };
    match s {
        Source::Code(lexer, code) => Made::Code(code::read(lexer, code)),
        Source::Full(of) => make(of, v, files, was),
        Source::Diagram(src) => {
            let Some(palette) = v.palette else {
                return Made::broken();
            };
            let drawn = mermaid::lay_out(src, &palette).and_then(|d| mermaid::paint(&d, v.width));
            picture(drawn, None)
        }
        Source::Image(address) => {
            let Some(files) = files else {
                return Made::broken();
            };
            if let Err(why) = image::local(address) {
                return picture(Err(why), None);
            }
            if let Some(Made::Picture {
                picture: old,
                stamp: Some(stamp),
                width,
            }) = was
                && (*width == v.width || old.as_ref().is_ok_and(|p| p.whole) || old.is_err())
                && files.stamp(address) == Some(*stamp)
            {
                return Made::Picture {
                    picture: old.clone(),
                    stamp: Some(*stamp),
                    width: v.width,
                };
            }
            match files.read(address, image::MAX_FILE) {
                Ok(f) => picture(image::decode(&f.bytes, v.width), Some(f.stamp)),
                Err(why) => picture(Err(why), None),
            }
        }
    }
}
