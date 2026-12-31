//! How code, diagrams and images look in the words: the same in a text block, in a part of a
//! decision and in the preamble. Each has a frame with its buttons; a place of about its size
//! stands there until it is made.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use folio_core::ThreadId;
use rune::{
    Color, Cursor, Cx, El, Image, ImageCache, IntersectionSpec, TextDecoration, TextHighlight, TextStyle, Tx, col, el,
    row,
};
use rune_kit::markdown::{CodeFrame, FenceContext, ImageFrame};
use rune_kit::syntax::Highlighter;
use rune_kit::{Button, ButtonVariant, ControlSize, Markdown, Preview};

use super::{MARGIN, Made, Reason, Source, code};
use crate::blocks::WORDS;
use crate::links::Link;
use crate::look::Look;
use crate::motion::Motion;
use crate::picked::Drawn;
use crate::say::{label, text};
use crate::search::HIT;
use crate::win::Window;
use crate::{beside, pieces};

/// The height of a place for a picture nobody has made yet, in points.
const PLACE: f32 = 160.0;

/// Where the words are: a question about a whole diagram or image goes there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Spot {
    /// Before the first block: nothing is asked about it.
    Preamble,
    /// The text of a block, or the bytes of it that are drawn between two cards of threads.
    Block(String, Option<Range<usize>>),
    Part(Drawn),
}

impl Spot {
    pub fn key(&self) -> String {
        match self {
            Spot::Preamble => "preamble".into(),
            Spot::Block(id, None) => format!("{WORDS}{id}"),
            Spot::Block(id, Some(range)) => pieces::key(id, range),
            Spot::Part(at) => at.key(),
        }
    }
}

/// One code block, diagram or image as this view draws it.
pub(super) struct Item {
    /// The key of its element.
    pub key: String,
    pub source: Option<Source>,
    pub made: Option<Arc<Made>>,
    /// The size it had when it was made before.
    pub size: Option<[f32; 2]>,
    pub range: Range<usize>,
    /// Its characters in the source.
    pub written: String,
    /// What Copy gives.
    pub copy: String,
    /// The code or the address, and the alternative text of an image.
    pub shows: String,
    pub alt: String,
    /// Its words are quoted by a thread or a question; `true`: the one the person is at.
    pub quoted: Option<bool>,
    /// The threads that quote it, where their cards stand beside the words.
    pub quotes: Vec<ThreadId>,
    /// The keys of the quotes and the changes that start in it.
    pub keys: Vec<String>,
    /// The match of the search the person is on is in it.
    pub hit: bool,
    /// The quotes and that match on its code.
    pub paints: Vec<TextHighlight>,
}

/// What every frame of one text needs.
pub(super) struct Frames {
    pub spot: Spot,
    pub look: Look,
    /// The element whose source was copied a moment ago.
    pub copied: Option<String>,
}

pub(super) fn with_code(md: Markdown, items: Rc<[Item]>, frames: Rc<Frames>) -> Markdown {
    let made: HashMap<(&'static str, Arc<str>), Arc<Made>> = items
        .iter()
        .filter_map(|i| match (&i.source, &i.made) {
            (Some(Source::Code(lexer, code)), Some(m)) => Some(((*lexer, code.clone()), m.clone())),
            _ => None,
        })
        .collect();
    // Rune keeps what the highlighter gave by the code and this key.
    let mut state = DefaultHasher::new();
    for i in items.iter() {
        (&i.shows, i.made.is_some()).hash(&mut state);
    }
    let highlighter = Highlighter::new(move |lang: Option<&str>, src: &str| {
        let key = lang.and_then(code::language).map(|lexer| (lexer, Arc::from(src)));
        match key.and_then(|k| made.get(&k)).map(|m| &**m) {
            Some(Made::Code(spans)) => spans.clone(),
            _ => Vec::new(),
        }
    });
    let (diagrams, look) = (items.clone(), frames.clone());
    let diffs = frames.clone();
    md.highlighter(highlighter.key(state.finish()))
        .diagram_renderer(move |src: &str, c: &FenceContext<'_>| Some(diagram(at(&diagrams, c.index, src)?, &look)))
        .code_frame(move |card, f: &CodeFrame<'_>| code_box(card, f, at(&items, f.index, f.source), &frames))
        .diff_frame(move |card, d| {
            let key = format!("media-{}-d{}", diffs.spot.key(), d.index);
            let head = head("diff", copy_button(&key, d.source, "copy_code", &diffs), diffs.look);
            col()
                .key(key)
                .w_full()
                .gap(diffs.look.page.space.tight)
                .child(head)
                .child(card)
        })
}

/// The item Rune draws: by its number, else (the two readings differ) by its words.
fn at<'a>(items: &'a [Item], index: usize, shows: &str) -> Option<&'a Item> {
    let same = |i: &&Item| i.shows.trim_end() == shows.trim_end();
    items.get(index).filter(same).or_else(|| items.iter().find(same))
}

fn head(lang: &str, copy: El, look: Look) -> El {
    let lang = label(lang).font(look.page.text.note).color(look.k.c.text_faint);
    row()
        .w_full()
        .gap(look.page.space.inline)
        .items_center()
        .child(lang.truncate().shrink())
        .child(el().grow(1.0))
        .child(copy)
}

/// The box of code with its language and Copy.
fn code_box(card: El, f: &CodeFrame<'_>, item: Option<&Item>, frames: &Frames) -> El {
    let look = frames.look;
    let lang = f.language.unwrap_or("");
    let Some(item) = item else {
        let key = format!("media-{}-x{}", frames.spot.key(), f.index);
        return col()
            .w_full()
            .child(head(lang, copy_button(&key, f.source, "copy_code", frames), look))
            .child(card);
    };
    let head = head(lang, copy_button(&item.key, &item.copy, "copy_code", frames), look);
    frame(item, look, vec![head, card])
}

/// A diagram that is not drawn: why, and its source as code.
fn undrawn(item: &Item, why: Reason, frames: &Frames) -> El {
    let look = frames.look;
    let c = &look.k.c;
    let buttons = row()
        .gap(look.page.space.inline)
        .child(copy_button(&item.key, &item.copy, "copy_source", frames))
        .children(ask_button(item, frames));
    let size = look.k.text_size(13.0);
    let font = TextStyle {
        size,
        line_height: look.k.text_size(20.0),
        ..look.k.ty.mono
    };
    let words = text(item.shows.clone())
        .font(font)
        .color(c.text_base)
        .by_line()
        .text_highlights(item.paints.clone())
        .selection_color(look.sel());
    let card = col()
        .role("code")
        .w_full()
        .radius(6.0)
        .clip_rounded(6.0)
        .fill(c.layer_01)
        .border(0.5, c.border_muted)
        .child(
            col()
                .key("scroll")
                .w_full()
                .scroll_x()
                .child(col().padding(12.0).child(words)),
        );
    let head = head("mermaid", buttons, look);
    frame(item, look, vec![head, reason(item, why, look), card])
}

fn reason(item: &Item, why: Reason, look: Look) -> El {
    text(look.tr(why.key()))
        .font(look.page.text.note)
        .color(look.holds)
        .wrap()
        .key(format!("{}-why", item.key))
}

fn button(label: String, key: String, look: Look, press: impl Fn(&mut Window, &mut Tx) + 'static) -> El {
    Button::new(label)
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(press)
        .build(look.k)
        .key(key)
}

fn copy_button(key: &str, source: &str, what: &str, frames: &Frames) -> El {
    let copied = frames.copied.as_deref() == Some(key);
    let label = frames.look.tr(if copied { "media_copied" } else { what });
    let (of, source) = (key.to_owned(), source.to_owned());
    button(label, format!("{key}-copy"), frames.look, move |s, tx| {
        s.copy_source(&of, &source, tx)
    })
}

/// Asks about the whole diagram or image; none before the first block.
fn ask_button(item: &Item, frames: &Frames) -> Option<El> {
    if frames.spot == Spot::Preamble {
        return None;
    }
    let (spot, range, written) = (frames.spot.clone(), item.range.clone(), item.written.clone());
    let label = frames.look.tr("ask");
    Some(button(label, format!("{}-ask", item.key), frames.look, move |s, tx| {
        s.ask_source(&spot, range.clone(), &written, tx)
    }))
}

/// The element of an item: it tells the window when it comes near the page and on it.
fn frame(item: &Item, look: Look, children: Vec<El>) -> El {
    let watch = |page: bool| {
        let margin = if page { 0.0 } else { MARGIN };
        let spec = IntersectionSpec::new()
            .root("page")
            .root_margin([margin, 0.0, margin, 0.0]);
        let key = item.key.clone();
        (spec, move |s: &mut Window, e, tx: &mut Tx| {
            s.crossed(&key, page, &e, tx)
        })
    };
    let mut inside = col().w_full().gap(look.page.space.tight).children(children);
    let drawn = |m: &Made| matches!(m, Made::Picture { picture: Ok(_), .. });
    let hides = match &item.source {
        Some(Source::Diagram(_)) => item.made.as_deref().is_none_or(drawn),
        Some(Source::Image(_)) => true,
        _ => false,
    };
    if hides {
        // No drawn words carry what stands on its source: one line at its top does.
        let line = look.page.text.body.line_px();
        let sign = |key: &String| el().absolute(0.0, 0.0).size(1.0, line).key(key.clone());
        inside = inside.children(item.keys.iter().map(sign));
        if item.hit {
            inside = inside.child(el().size(0.0, 0.0).key(HIT));
        }
        inside = beside::follow_picture(inside, item.quotes.clone());
    }
    let outside = col().key(item.key.clone()).w_full();
    if item.source.is_none() {
        return outside.child(inside);
    }
    let ((near, came), (page, seen)) = (watch(false), watch(true));
    outside
        .on_intersection(near, came)
        .child(inside.on_intersection(page, seen))
}

fn diagram(item: &Item, frames: &Frames) -> El {
    let look = frames.look;
    let shown = match item.made.as_deref() {
        None => waiting(item, look.tr("diagram_waits"), look),
        Some(Made::Picture { picture: Ok(p), .. }) => {
            let label = look.tf("diagram_label", &[("what", &p.said)]);
            picture(item, p, label, look)
        }
        Some(Made::Picture { picture: Err(why), .. }) => return undrawn(item, *why, frames),
        Some(_) => return undrawn(item, Reason::DiagramWrong, frames),
    };
    let copy = copy_button(&item.key, &item.copy, "copy_source", frames);
    let buttons = row()
        .w_full()
        .gap(look.page.space.inline)
        .child(el().grow(1.0))
        .child(copy);
    let buttons = buttons.children(ask_button(item, frames));
    frame(item, look, vec![shown, buttons])
}

/// The border of a picture whose source is quoted.
fn border(item: &Item, look: Look) -> (f32, Color) {
    match item.quoted {
        Some(true) => (3.0, look.accent),
        Some(false) => (2.0, look.accent.alpha(0.6)),
        None => (0.0, Color::TRANSPARENT),
    }
}

fn picture(item: &Item, p: &super::Picture, label: String, look: Look) -> El {
    let [w, h] = p.size;
    let (from, source) = (format!("{}-open", item.key), item.source.clone());
    let (width, color) = border(item, look);
    let shown = el()
        .key(from.clone())
        .role("image")
        .label(label.clone())
        .w_full()
        .max_w(w)
        .aspect_ratio(w / h)
        .pixels(&p.pixels)
        .radius(4.0)
        .border(width, color)
        .cursor(Cursor::ZoomIn);
    shown.on_press(move |s: &mut Window| {
        if let Some(source) = &source {
            s.open_picture(&from, source, &label);
        }
    })
}

/// The place of a picture nobody has made yet: of its size when it was made before.
fn waiting(item: &Item, words: String, look: Look) -> El {
    let (width, color) = border(item, look);
    let place = col()
        .key(format!("{}-waits", item.key))
        .w_full()
        .items_center()
        .justify_center()
        .radius(4.0)
        .border(width, color)
        .fill(look.fill())
        .child(text(words).font(look.page.text.note).color(look.k.c.text_faint).wrap());
    match item.size {
        Some([w, h]) => place.max_w(w).aspect_ratio(w / h),
        None => place.h(PLACE),
    }
}

pub(super) fn with_images(md: Markdown, items: Rc<[Item]>, frames: Rc<Frames>) -> Markdown {
    thread_local! {
        /// Rune gives an image its frame only when there is a picture; this one never shows.
        static READY: Image = {
            let image = ImageCache::new(Arc::new(|| {})).rgba(1, 1, vec![0; 4]);
            let _ = image.wait();
            image
        };
    }
    let next = std::cell::Cell::new(0);
    md.images(|_| Some(READY.with(Image::clone)))
        .image_frame(move |_, f: &ImageFrame<'_>| {
            // Rune says no number: the images come in the order of the source.
            let from = next.get().min(items.len());
            let rest = items[from..].iter().chain(&items[..from]);
            let found = rest.enumerate().find(|(_, i)| i.shows == f.src);
            match found {
                Some((i, item)) => {
                    next.set((from + i + 1) % items.len());
                    image(item, &frames)
                }
                None => text(f.alt.to_owned()).wrap(),
            }
        })
}

fn image(item: &Item, frames: &Frames) -> El {
    let look = frames.look;
    let mut shown = match item.made.as_deref() {
        None => vec![waiting(item, look.tr("image_waits"), look)],
        Some(Made::Picture { picture: Ok(p), .. }) => {
            let what = if item.alt.is_empty() { &item.shows } else { &item.alt };
            vec![picture(item, p, look.tf("image_label", &[("what", what)]), look)]
        }
        Some(m) => {
            let why = match m {
                Made::Picture { picture: Err(why), .. } => *why,
                _ => Reason::ImageBroken,
            };
            vec![reason(item, why, look), link(item, look)]
        }
    };
    if let Some(ask) = ask_button(item, frames) {
        let line = row().key("asks").w_full();
        shown.push(line.child(el().grow(1.0)).child(ask));
    }
    frame(item, look, shown)
}

/// An image that is not shown stays a link with its description, else with its address: the
/// person may open it, folio does not.
fn link(item: &Item, look: Look) -> El {
    let words = if item.alt.trim().is_empty() {
        &item.shows
    } else {
        &item.alt
    };
    let to = Link::of(&item.shows);
    let aside = to.clone();
    let (width, color) = border(item, look);
    let words = text(words.clone())
        .font(look.page.text.body)
        .color(look.accent)
        .text_decoration(TextDecoration::underline(0..words.len()))
        .wrap();
    row().key("away").w_full().child(
        words
            .key(format!("{}-link", item.key))
            .role("link")
            .help(item.shows.clone())
            .border(width, color)
            .cursor(Cursor::Pointer)
            .on_secondary_press(move |s: &mut Window, at: rune::PointerPress, tx: &mut Tx| {
                crate::links::menu(s, aside.clone(), at, tx)
            })
            .on_press(move |s: &mut Window, tx: &mut Tx| s.follow(&to, tx)),
    )
}

/// The picture open over the window: the wheel, a pinch and the buttons make it larger, Esc and
/// «Закрыть» close it; the page under it stays where it was.
pub(crate) fn overlay(s: &Window, cx: &mut Cx<Window>, look: Look) -> Option<El> {
    let open = s.media.open.as_ref()?;
    let p = s.media.opened()?;
    let shown = el()
        .key("media-zoom")
        .role("image")
        .label(open.label.clone())
        .pixels(&p.pixels);
    let shown = shown.fill(look.k.c.bg_base);
    let (w, h) = cx.window_size();
    // The kit's viewer springs or stands still: a soft window has no travel either.
    let reduced = s.motion() != Motion::Lively;
    let preview = Preview::new(|s: &mut Window| &mut s.media.zoom, p.size, shown)
        .on_close(|s: &mut Window, tx: &mut Tx| s.close_picture(tx))
        .labels(
            look.tr("zoom_out"),
            look.tr("zoom_fit"),
            look.tr("zoom_in"),
            look.tr("zoom_close"),
        )
        .label(open.label.clone())
        .focus_return(open.from.clone());
    Some(preview.build(&s.media.zoom, look.k, [w, h], reduced))
}
