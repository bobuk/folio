//! Anchoring a thread again by hand (SPEC §7, «Threads beside their words»): the card of a thread
//! whose words cannot be told says why, and a press on it lets the person select the right words
//! in any block or in a part of a decision. Nothing is written before they confirm; the host
//! takes the words only when the text still reads as it did at the selection.

use folio_core::{
    Anchor, Block, CharRange, ContentVersion, Document, Error, Found, Kind, PartRange, Resolution, Thread, ThreadId,
};
use rune::{Align, El, ElementInfo, Side, TextSelection, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::look::{Look, main_button};
use crate::picked::{self, InText, Picked};
use crate::win::Window;

/// The words the person selected for the thread.
#[derive(Clone, Debug, PartialEq)]
enum Words {
    /// In the text of a block, as it was at the selection.
    Text {
        range: CharRange,
        base: ContentVersion,
    },
    Part(PartRange),
}

#[derive(Clone, Debug, PartialEq)]
struct Chosen {
    block: String,
    words: Words,
    quote: String,
    /// The box of the selection; the question to confirm stands under it.
    rect: Option<[f32; 4]>,
}

/// The thread the person anchors again, the words they selected, or why those were not taken.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Moving {
    thread: ThreadId,
    chosen: Option<Chosen>,
    /// The key of the words that say why.
    refused: Option<&'static str>,
}

/// The document still asks the person where this thread belongs.
fn asks(d: &Document, t: &Thread) -> bool {
    !t.closed() && !d.done() && d.find(&t.anchor).uncertain()
}

impl Moving {
    pub fn stands(&self, d: &Document) -> bool {
        d.thread(&self.thread).is_some_and(|t| asks(d, t))
    }

    /// The characters selected in the text of `b`, while it reads as it did.
    pub fn in_text(&self, b: &Block) -> Option<CharRange> {
        match self.chosen.as_ref().filter(|c| c.block == b.id)?.words.clone() {
            Words::Text { range, base } => (b.content_version() == base).then_some(range),
            Words::Part(_) => None,
        }
    }

    /// The words selected in a part of the decision `b`.
    pub fn in_part(&self, b: &Block) -> Option<&PartRange> {
        match &self.chosen.as_ref().filter(|c| c.block == b.id)?.words {
            Words::Part(words) => Some(words),
            Words::Text { .. } => None,
        }
    }
}

impl Window {
    /// The next selection says where `thread` belongs.
    fn start_moving(&mut self, thread: ThreadId) {
        crate::composer::close_untouched(self);
        self.hint = None;
        self.beside.moving = Some(Moving {
            thread,
            chosen: None,
            refused: None,
        });
    }

    /// Esc, or a press on the button: nothing changes.
    pub(crate) fn stop_moving(&mut self) -> bool {
        self.beside.moving.take().is_some()
    }

    fn choose(&mut self, chosen: Result<Chosen, &'static str>) {
        if let Some(m) = &mut self.beside.moving {
            (m.chosen, m.refused) = match chosen {
                Ok(c) => (Some(c), None),
                Err(why) => (None, Some(why)),
            };
        }
    }

    /// Moves the thread to the selected words. The host looks for them in the document it has
    /// now; when that text is another one, the thread stays and the person selects again.
    fn confirm_moving(&mut self, tx: &mut Tx) {
        let Some(m) = self.beside.moving.clone() else { return };
        let Some(c) = m.chosen else { return };
        let (thread, block) = (m.thread.clone(), Some(c.block));
        let kind = match c.words {
            Words::Text { range, base } => Kind::Reanchor {
                thread,
                range: Some(range),
                block,
                base: Some(base),
            },
            Words::Part(words) => Kind::ReanchorPart { thread, words, block },
        };
        match self.op_result(kind, None) {
            Ok(()) => {
                self.beside.moving = None;
                tx.scroll_into_view(format!("thread-{}", m.thread));
            }
            Err(e) => {
                let changed = matches!(e, Error::Stale { .. }) || e.rule().starts_with("part.");
                // Another refusal stands on top of the page in its own words.
                if changed {
                    self.error = None;
                }
                self.choose(Err(if changed { "reattach_changed" } else { "reattach_failed" }));
            }
        }
    }
}

/// A finished selection while a thread waits for its words.
pub(crate) fn take(sel: &TextSelection, tx: &mut Tx) {
    let sel = sel.clone();
    tx.read_elements(move |s: &mut Window, els, _| {
        let chosen = chosen(s, &sel, els);
        if let Some(chosen) = chosen {
            s.choose(chosen);
        }
    });
}

/// The words of a selection; `None`: it is not over the text of the document.
fn chosen(s: &Window, sel: &TextSelection, els: &[ElementInfo]) -> Option<Result<Chosen, &'static str>> {
    let text = |path: &str| els.iter().find(|e| e.path == path).and_then(|e| e.text.as_deref());
    let d = &s.snap.document;
    let anchor = |b: &str, words: &Words| {
        let block = d.block(b)?;
        match words {
            Words::Text { range, .. } => {
                let text = block.text();
                Anchor::capture(b, &text, range.start, range.end).map(|a| (a, text))
            }
            Words::Part(words) => words.find(block).ok().map(|(_, a)| (a, words.seen.clone())),
        }
    };
    let make = |block: String, words: Words| {
        let (anchor, text) = anchor(&block, &words).ok_or("reattach_unclear")?;
        // The same words with the same text around them stand somewhere else too: the thread
        // would have no certain place there either.
        if matches!(anchor.resolve(&text), Resolution::Ambiguous { .. }) {
            return Err("reattach_twice");
        }
        Ok(Chosen {
            block,
            words,
            quote: anchor.quote,
            rect: s.last_rect.get(),
        })
    };
    if s.decision_parts() && picked::in_parts(sel) {
        return match picked::picked(sel, d, text) {
            Picked::NoPart => None,
            Picked::Blocks => Some(Err("reattach_one")),
            Picked::Across => Some(Err("one_part")),
            Picked::Unclear => Some(Err("reattach_unclear")),
            Picked::Words { block, words } => Some(make(block, Words::Part(words))),
        };
    }
    match picked::in_text(sel, d, text) {
        InText::Nothing => None,
        InText::Blocks => Some(Err("reattach_one")),
        InText::Words { range: None, .. } => Some(Err("reattach_unclear")),
        InText::Words {
            block,
            range: Some(range),
        } => {
            let base = d.block(&block)?.content_version();
            Some(make(block, Words::Text { range, base }))
        }
    }
}

fn note(words: String, color: rune::Color, key: String, look: Look) -> El {
    text(words).font(look.page.text.note).color(color).wrap().key(key)
}

fn cancel(key: String, look: Look) -> El {
    Button::new(look.tr("cancel"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(|s: &mut Window| {
            s.stop_moving();
        })
        .build(look.k)
        .key(key)
}

/// In the card of a thread with no certain place: why, and the way to say where it belongs.
pub(crate) fn offer(s: &Window, t: &Thread, look: Look) -> Option<El> {
    let d = &s.snap.document;
    if !s.beside.on || t.closed() {
        return None;
    }
    let why = match d.find(&t.anchor) {
        Found::Ambiguous { count } => look.tf("why_ambiguous", &[("n", &count.to_string())]),
        Found::Orphaned if d.block(t.block()).is_none() => look.tr("reattach_no_block"),
        Found::Orphaned if t.anchor.part.is_some() => look.tr("part_orphaned"),
        Found::Orphaned => look.tr("why_orphaned"),
        _ => return None,
    };
    let c = col()
        .key(format!("uncertain-{}", t.id))
        .w_full()
        .gap(look.page.space.tight);
    let c = c.child(note(why, look.holds, format!("uncertain-why-{}", t.id), look));
    if d.done() {
        return Some(c);
    }
    let id = t.id.clone();
    if s.beside.moving.as_ref().is_some_and(|m| m.thread == t.id) {
        let hint = note(
            look.tr("reattach_select"),
            look.k.c.text_strong,
            format!("reattach-hint-{}", t.id),
            look,
        );
        return Some(
            c.child(hint)
                .child(row().child(cancel(format!("reattach-stop-{}", t.id), look))),
        );
    }
    let start = Button::new(look.tr("reattach"))
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .help(look.tr("reattach_help"))
        .on_press(move |s: &mut Window| s.start_moving(id.clone()))
        .build(look.k)
        .key(format!("reattach-{}", t.id));
    Some(c.child(row().child(start)))
}

/// At the selection, over the text: the old words, the new ones, and the two answers; or why the
/// selection gives none.
pub(crate) fn floating(s: &Window, look: Look) -> Option<El> {
    let m = s.beside.moving.as_ref()?;
    let k = look.k;
    let ty = &look.page.text;
    let card = col()
        .key("reattach-pop")
        .w(340.0)
        .gap(8.0)
        .padding(12.0)
        .radius(10.0)
        .fill(k.c.surface_raised_base)
        .border(
            1.0,
            if m.refused.is_some() {
                look.holds
            } else {
                k.c.border_weak
            },
        );
    let words = |t: &str, color, key: &str| text(t).font(ty.small).color(color).wrap().max_lines(3).key(key);
    let (card, rect) = match (&m.chosen, m.refused) {
        (Some(c), _) => {
            let was = s.snap.document.thread(&m.thread)?.anchor.quote.clone();
            let confirm = main_button(look.tr("reattach_confirm"), look)
                .on_press(|s: &mut Window, tx: &mut Tx| s.confirm_moving(tx))
                .build(k)
                .key("reattach-confirm");
            let buttons = row().w_full().gap(look.page.space.inline).items_center();
            let card = card
                .child(
                    text(look.tr("reattach_title"))
                        .font(ty.small_strong)
                        .color(k.c.text_strong)
                        .wrap(),
                )
                .child(words(&format!("«{was}»"), k.c.text_muted, "reattach-was"))
                .child(words(&format!("«{}»", c.quote), k.c.text_strong, "reattach-now"))
                .child(buttons.child(confirm).child(cancel("reattach-cancel".into(), look)));
            (card, c.rect)
        }
        (None, Some(why)) => (
            card.child(words(&look.tr(why), k.c.text_strong, "reattach-refused")),
            None,
        ),
        (None, None) => return None,
    };
    let at = rect.or_else(|| s.last_rect.get())?;
    Some(card.anchored_rect(at, Side::Bottom, Align::Start, 6.0))
}
