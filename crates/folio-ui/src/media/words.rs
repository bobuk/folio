//! Words with code, diagrams and images: what is in them is read once, and their elements are made
//! again only when something they show changed. A large page is drawn anew often (an answer came,
//! the outline moved on), and most of it is as it was.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use folio_core::ThreadId;
use rune::{Color, El, TextHighlight, memo};
use rune_kit::Markdown;

use super::frame::{Frames, Item, Spot, with_code, with_images};
use super::{Source, code};
use crate::leaves::{self, Fence, Picture};
use crate::look::Look;
use crate::motion::wave::Coming;
use crate::search::{HIT, Marks};
use crate::signs::{self, Sign, Signs};
use crate::win::Window;

/// One text of the document as this view draws it.
pub(crate) struct Words<'a> {
    pub spot: Spot,
    pub src: &'a str,
    /// The quotes and the changed words in it.
    pub signs: Signs,
    /// The matches of the search painted in it, and the one the person is on.
    pub marks: Marks,
    pub hit: Option<Range<usize>>,
    /// How they come in now.
    pub coming: Option<Coming>,
    pub color: Color,
}

/// The code, the diagrams and the images of one text.
pub(super) struct Parsed {
    src: String,
    fences: Vec<(Fence, Option<Source>)>,
    pictures: Vec<(Picture, Source)>,
}

impl Parsed {
    fn of(src: &str) -> Parsed {
        let drawn = leaves::drawn(src);
        let picture = |p: Picture| {
            let source = Source::Image(p.address.as_str().into());
            (p, source)
        };
        Parsed {
            src: src.to_owned(),
            fences: drawn
                .fences
                .into_iter()
                .map(|f| (of_fence(&f), f))
                .map(|(s, f)| (f, s))
                .collect(),
            pictures: drawn.pictures.into_iter().map(picture).collect(),
        }
    }
}

/// `md` over the words `w`, with their code, diagrams and images when the host has them on;
/// `finish` makes its element, with the key of the spot.
pub(crate) fn draw(s: &Window, md: Markdown, mut w: Words<'_>, look: Look, finish: impl FnOnce(Markdown) -> El) -> El {
    let mut marks = signs::paint(s, &w.signs, look);
    marks.extend_from_slice(&w.marks);
    let coming = w.coming.take();
    let frame = coming.as_ref().map(Coming::version);
    let md = match coming {
        Some(c) => c.on(md),
        None => md,
    };
    if !s.media.on || !may_have(w.src) {
        return finish(md.highlights(marks));
    }
    let parsed = s.media.parsed(&w.spot.key(), w.src);
    let items = Items::of(s, &w, &parsed);
    let version = items.version(s, &w, &marks, frame);
    memo(w.spot.key(), version, || {
        finish(items.dress(s, md, &w, look).highlights(marks))
    })
}

/// Rune draws an indented block as code too.
fn may_have(src: &str) -> bool {
    ["```", "~~~", "![", "    ", "\t"].iter().any(|m| src.contains(m))
}

struct Items<'a> {
    parsed: &'a Parsed,
}

impl<'a> Items<'a> {
    /// Tells the window what is drawn, also when the elements are the ones of the view before.
    fn of(s: &Window, w: &Words<'_>, parsed: &'a Parsed) -> Items<'a> {
        let base = w.spot.key();
        for (i, (_, source)) in parsed.fences.iter().enumerate() {
            if let Some(source) = source {
                s.media.draws(&key(&base, "c", i), source);
            }
        }
        for (i, (_, source)) in parsed.pictures.iter().enumerate().filter(|_| s.media.files.is_some()) {
            s.media.draws(&key(&base, "p", i), source);
        }
        Items { parsed }
    }

    /// Another number when the words must be drawn anew.
    fn version(&self, s: &Window, w: &Words<'_>, marks: &Marks, frame: Option<u32>) -> u64 {
        let media = &s.media;
        let mut h = DefaultHasher::new();
        (w.src, marks, &w.hit, media.look.get(), frame).hash(&mut h);
        w.color.hex().hash(&mut h);
        let copied = media.copied.as_ref().map(|(key, _)| key);
        let base = format!("media-{}-", w.spot.key());
        copied.filter(|key| key.starts_with(&base)).hash(&mut h);
        let fences = self.parsed.fences.iter().filter_map(|(_, s)| s.as_ref());
        for source in fences.chain(self.parsed.pictures.iter().map(|(_, s)| s)) {
            media.shown(source).hash(&mut h);
            media.size(source).map(|s| s.map(f32::to_bits)).hash(&mut h);
        }
        h.finish()
    }

    fn dress(&self, s: &Window, md: Markdown, w: &Words<'_>, look: Look) -> Markdown {
        let (media, src) = (&s.media, w.src);
        let base = w.spot.key();
        let item = |mark: &str, i: usize, source: Option<&Source>, range: &Range<usize>| Item {
            key: key(&base, mark, i),
            made: source.and_then(|s| media.made(s)),
            size: source.and_then(|s| media.size(s)),
            source: source.cloned(),
            quoted: quoted(s, &w.signs, range),
            quotes: if s.beside.on {
                quotes(&w.signs, range)
            } else {
                Vec::new()
            },
            keys: keys(s, &w.signs, range),
            hit: w.hit.as_ref().is_some_and(|h| meet(h, range)),
            written: src[range.clone()].to_owned(),
            range: range.clone(),
            copy: String::new(),
            shows: String::new(),
            alt: String::new(),
            paints: Vec::new(),
        };
        let fences: Rc<[Item]> = (self.parsed.fences.iter().enumerate())
            .map(|(i, (f, source))| Item {
                copy: f.exact.clone(),
                shows: f.code.clone(),
                paints: paints(s, w, f, look),
                ..item("c", i, source.as_ref(), &f.range)
            })
            .collect();
        let pictures: Rc<[Item]> = (self.parsed.pictures.iter().enumerate())
            .filter(|_| media.files.is_some())
            .map(|(i, (p, source))| Item {
                shows: p.address.clone(),
                alt: p.alt.clone(),
                ..item("p", i, Some(source), &p.range)
            })
            .collect();
        let copied = media.copied.as_ref().map(|(key, _)| key.clone());
        let spot = w.spot.clone();
        let frames = Rc::new(Frames { spot, look, copied });
        let md = with_code(md.scroll_wide(true), fences, frames.clone());
        match pictures.is_empty() {
            true => md,
            false => with_images(md, pictures, frames),
        }
    }
}

/// The key of the element of a code block (`c`) or an image (`p`) of the words `base`.
fn key(base: &str, mark: &str, i: usize) -> String {
    format!("media-{base}-{mark}{i}")
}

fn meet(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

/// The words in `range` are quoted; `true`: by the thread or the question the person is at.
fn quoted(s: &Window, signs: &Signs, range: &Range<usize>) -> Option<bool> {
    let mine = signs.iter().filter(|(r, _)| meet(r, range));
    mine.filter_map(|(_, sign)| match sign {
        Sign::Quote(t) => Some(s.beside.lit(t)),
        Sign::Written => Some(true),
        Sign::Changed(_) => None,
    })
    .max()
}

/// The open threads that quote words in `range`.
fn quotes(signs: &Signs, range: &Range<usize>) -> Vec<ThreadId> {
    let mine = signs.iter().filter(|(r, _)| meet(r, range));
    mine.filter_map(|(_, sign)| match sign {
        Sign::Quote(t) => Some(t.clone()),
        _ => None,
    })
    .collect()
}

/// The keys of what starts in `range`. What starts before it has its key on the words there.
fn keys(s: &Window, signs: &Signs, range: &Range<usize>) -> Vec<String> {
    let mine = signs.iter().filter(|(r, _)| range.contains(&r.start));
    mine.filter_map(|(_, sign)| sign.key(s)).collect()
}

/// How the signs and the match are painted on the code of `f`, drawn as text. Not at all in an
/// indented block: its code does not stand in the source as one piece.
fn paints(s: &Window, w: &Words<'_>, f: &Fence, look: Look) -> Vec<TextHighlight> {
    let Some(at) = w.src[f.range.clone()].find(&f.code).map(|i| f.range.start + i) else {
        return Vec::new();
    };
    let inside = |r: &Range<usize>| {
        let (start, end) = (r.start.max(at) - at, r.end.min(at + f.code.len()).saturating_sub(at));
        (start < end).then_some(start..end)
    };
    let signs = w.signs.iter().filter_map(|(r, sign)| {
        let mark = TextHighlight::new(inside(r)?, sign.color(s, look));
        Some(match sign.key(s) {
            Some(key) => mark.key(key),
            None => mark,
        })
    });
    let hit = w.hit.as_ref().and_then(inside);
    let hit = hit.map(|r| look.k.find_highlight(r, true).key(HIT));
    signs.chain(hit).collect()
}

/// What is made for a fence: a diagram, colours, or nothing for code in no known language.
fn of_fence(f: &Fence) -> Option<Source> {
    let words = || Arc::from(f.code.as_str());
    match is_diagram(&f.lang) {
        true => Some(Source::Diagram(words())),
        false => code::language(&f.lang).map(|lexer| Source::Code(lexer, words())),
    }
}

fn is_diagram(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("mermaid")
}

impl super::Media {
    /// What is in `src`, the words of the element `key`: read once.
    fn parsed(&self, key: &str, src: &str) -> Rc<Parsed> {
        let mut texts = self.texts.borrow_mut();
        let old = self.texts_before.borrow_mut().remove(key);
        let had = texts.get(key).cloned().or(old).filter(|p| p.src == src);
        let parsed = had.unwrap_or_else(|| Rc::new(Parsed::of(src)));
        texts.insert(key.to_owned(), parsed.clone());
        parsed
    }
}
