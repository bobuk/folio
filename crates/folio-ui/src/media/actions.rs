//! What the person does with code, diagrams and images: copies a source, asks about a whole one,
//! opens a picture over the window.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use folio_core::{Anchor, CharRange, PartRange, char_range};
use rune::{ElementInfo, IntersectionEntry, ScrollPos, ScrollSource, Tx};

use super::frame::Spot;
use super::schedule::Jobs;
use super::{MediaWork, Source, Zoomed};
use crate::unfinished::Place;
use crate::win::Window;

/// How long «copied» shows, in seconds.
const SAID: f64 = 1.6;

/// The path of the first words on the page. None at its very top: what is above them there comes
/// into view, and not where the words are of a place that goes.
fn reading(els: &[ElementInfo]) -> Option<String> {
    let page = els.iter().position(|e| e.key.as_deref() == Some("page"))?;
    let [_, top, _, height] = els[page].rect;
    let start = format!("{}/", els[page].path);
    let mut inside = els[page + 1..].iter().take_while(|e| e.path.starts_with(&start));
    if inside.next()?.rect[1] > top - 0.5 {
        return None;
    }
    let mut item = String::from("/");
    for e in inside.filter(|e| e.rect[1] + e.rect[3] > top + 1.0 && e.rect[1] < top + height) {
        if e.path.starts_with(&item) {
            continue;
        }
        if e.key.as_deref().is_some_and(|k| k.starts_with("media-")) {
            item = format!("{}/", e.path);
        } else if e.text.is_some() {
            return Some(e.path.clone());
        }
    }
    None
}

impl Window {
    /// Code, diagrams and images are made by `jobs`: a test lets each one go when it wants.
    pub fn with_media_jobs(mut self, jobs: Arc<dyn Jobs>) -> Window {
        self.media.run_with(jobs);
        self
    }

    /// How much is made now, waits and is kept (docs/format.md has the limits).
    pub fn media_work(&self) -> MediaWork {
        self.media.work()
    }

    /// True when something was made that the page must show.
    pub(crate) fn poll_media(&mut self, tx: &mut Tx) -> bool {
        let now = tx.clock();
        let glides = self.media.zoom.poll(now, tx);
        let wait = |secs: f64| tx.wake_after(Duration::from_secs_f64(secs.max(0.0)));
        let [draw, show] = self.media.poll(now, wait);
        if show {
            tx.read_elements(|s: &mut Window, els, tx| {
                if !s.media.show() {
                    return tx.live_only();
                }
                // A picture takes more room than its place had: the words the person reads stay.
                if let Some(words) = reading(els) {
                    tx.keep_on_screen(words);
                }
            });
        }
        glides || draw
    }

    /// The page moved: what is made meanwhile waits until it stands still.
    pub(crate) fn page_moved(&mut self, pos: ScrollPos, tx: &mut Tx) {
        if pos.source != ScrollSource::None {
            self.media.scrolled(tx.clock());
        }
        match self.nav.can.any() || self.changes.on {
            true => self.scrolled(pos, tx),
            false => tx.live_only(),
        }
    }

    /// Puts `source` on the clipboard; its button says so for a moment.
    pub(super) fn copy_source(&mut self, key: &str, source: &str, tx: &mut Tx) {
        let key = key.to_owned();
        tx.copy_then(source, move |s: &mut Window, done, tx| {
            if done.is_ok() {
                s.media.copied = Some((key, tx.clock() + SAID));
                tx.wake_after(Duration::from_secs_f64(SAID));
            }
        });
    }

    /// Opens a question on bytes `range` of the words of `spot`: a whole diagram or image. `written`
    /// is what the page drew there; when the words are other ones now, it does nothing.
    pub(super) fn ask_source(&mut self, spot: &Spot, range: Range<usize>, written: &str, tx: &mut Tx) {
        let d = &self.snap.document;
        let place = match spot {
            Spot::Preamble => None,
            Spot::Block(id, piece) => d.block(id).map(|b| b.text()).and_then(|text| {
                let from = piece.as_ref().map_or(0, |p| p.start);
                let range = from + range.start..from + range.end;
                (text.get(range.clone())? == written).then_some(())?;
                let r = char_range(&text, range);
                Anchor::capture(id, &text, r.start, r.end).map(Place::Ask)
            }),
            Spot::Part(at) => {
                let dec = d.block(&at.block).and_then(|b| b.content.decision());
                dec.and_then(|dec| {
                    let text = at.text(dec)?;
                    (text.get(range.clone())? == written).then_some(())?;
                    let r = char_range(text, range);
                    let range = CharRange {
                        start: r.start,
                        end: r.end,
                    };
                    let words = match at.option {
                        Some(i) => PartRange::of_option(dec, at.kind, i, range),
                        None => PartRange::new(dec, at.kind, range),
                    }?;
                    let block = at.block.clone();
                    Some(Place::AskPart { block, words })
                })
            }
        };
        if let Some(place) = place {
            self.ask_under_block(place, tx);
        }
    }

    /// The element `key` came near the page (or on it, `page`), or went.
    pub(super) fn crossed(&mut self, key: &str, page: bool, e: &IntersectionEntry, tx: &mut Tx) {
        self.media.crossed(key, page, e.is_intersecting);
        // The view shows none of it; the poll asks for what is needed now.
        tx.live_only();
        tx.wake_after(Duration::ZERO);
    }

    /// Opens a picture over the window.
    pub(super) fn open_picture(&mut self, from: &str, source: &Source, label: &str) {
        self.media.zoom.reset();
        self.media.open = Some(Zoomed {
            from: from.to_owned(),
            source: source.clone(),
            label: label.to_owned(),
        });
        self.media.ask();
    }

    pub(super) fn close_picture(&mut self, tx: &mut Tx) {
        self.media.open = None;
        self.media.zoom.reset();
        // The page is before the person again, and they did that.
        self.changes.sight.act(tx);
    }
}
