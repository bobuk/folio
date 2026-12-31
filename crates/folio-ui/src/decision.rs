//! A decision whose question, options, own answer and reason are Markdown a question can be
//! asked about (SPEC §7, [`crate::Host::decision_parts`]). An option is chosen by one click on
//! its row; a drag or a double click selects words and chooses nothing, so the choice waits
//! until a second click can no longer come. The saved own answer opens by its own button.

use folio_core::{Block, ContentVersion, Decision, Kind, PartKind, byte_range};
use rune::{Color, El, TextSelection, Tx, col, el};
use rune_kit::{Button, ButtonVariant, ControlSize, MarkdownStyle};

use crate::beside;
use crate::edit::{self, Writes};
use crate::look::Look;
use crate::media::{self, Spot, Words};
use crate::navigation::place;
use crate::option_row::{self, standing};
use crate::picked::Drawn;
use crate::say::{markdown, text};
use crate::search::{self, Field, nth};
use crate::signs::{Sign, Signs};
use crate::win::Window;

/// A choice by a click that may still be the first of two.
#[derive(Clone, Debug, PartialEq)]
pub struct Waiting {
    block: String,
    option: usize,
    /// The decision's version as drawn at the click: a change since then refuses the choice.
    base: ContentVersion,
    /// When no second click can come any more, on Rune's clock.
    due: f64,
}

impl Window {
    /// A press on option `i` of the decision drawn on version `base`: at once from the keyboard,
    /// after the time of a double click from the pointer. A second click adds nothing: with
    /// words selected it takes the choice back ([`Window::forget_pick`]), with none (beside the
    /// text) the first one stands.
    pub(crate) fn press_option(&mut self, block: &str, i: usize, base: ContentVersion, tx: &mut Tx) {
        let clicks = tx.press_clicks();
        // A drag over one letter is as short as a click: it selected the letter, and chooses nothing.
        if clicks > 1 || clicks == 1 && self.dragged {
            return;
        }
        let due = tx.clock() + tx.double_click_interval();
        self.waiting = Some(Waiting {
            block: block.to_owned(),
            option: i,
            base,
            due,
        });
        match clicks {
            0 => {
                self.finish_pick(None);
            }
            _ => tx.wake_at(due),
        }
    }

    /// The click was the start of a selection of the option's own words: it chooses nothing.
    /// Words picked elsewhere right after a click leave its choice.
    pub(crate) fn forget_pick(&mut self, sel: &TextSelection) {
        let here = |w: &Waiting| {
            let row = format!("opt-{}-{}", w.block, w.option);
            sel.texts().iter().any(|t| t.path().split('/').any(|p| p == row))
        };
        self.waiting.take_if(|w| here(w));
    }

    /// Makes the choice whose time has come (`clock`; any waiting one with `None`). True when
    /// there was one.
    pub(crate) fn finish_pick(&mut self, clock: Option<f64>) -> bool {
        let due = |w: &Waiting| clock.is_none_or(|now| now >= w.due);
        let Some(w) = self.waiting.take_if(|w| due(w)) else {
            return false;
        };
        let same = |b: &Block| b.content_version() == w.base;
        if self.snap.document.block(&w.block).is_some_and(same) {
            self.pick(&w.block, w.option);
        } else {
            let kind = Kind::Pick {
                block: w.block.clone(),
                option: w.option,
                base: Some(w.base),
            };
            self.op(kind, Some(w.block));
        }
        true
    }

    pub(crate) fn waits_on(&self, block: &str, i: usize) -> bool {
        self.waiting.as_ref().is_some_and(|w| w.block == block && w.option == i)
    }
}

/// The question, who stands behind the decision, the options, the own answer, the reason.
pub fn decision(s: &Window, b: &Block, dec: &Decision, look: Look) -> El {
    let space = &look.page.space;
    let mut c = col().key(format!("decision-{}", b.id)).w_full().gap(space.block);
    if !dec.question.trim().is_empty() {
        c = c.child(part(s, b, dec, PartKind::Question, None, look));
        c = c.children(beside::after(s, b, PartKind::Question, None, look));
    }
    c = c.children(standing(s, b, dec, look));
    let current = dec.chosen.filter(|_| dec.own.is_none());
    let rows = (0..dec.options.len()).flat_map(|i| {
        let parts = [PartKind::OptionLabel, PartKind::OptionText].into_iter();
        let cards = parts.flat_map(move |kind| beside::after(s, b, kind, Some(i), look));
        std::iter::once(option(s, b, dec, i, current == Some(i), look)).chain(cards)
    });
    c = c.child(option_row::list(
        s,
        b,
        look,
        rows.collect::<Vec<_>>()
            .into_iter()
            .chain([own(s, b, dec, look)])
            .collect(),
    ));
    c = c.children(beside::after(s, b, PartKind::Own, None, look));
    if !dec.reason.trim().is_empty() {
        c = c.child(part(s, b, dec, PartKind::Reason, None, look));
        c = c.children(beside::after(s, b, PartKind::Reason, None, look));
    }
    if let Some(e) = s.editor_on(&b.id, Writes::Own) {
        return place(s, c.child(edit::editor(s, e, dec.own.clone(), look)), look);
    }
    if let Some(e) = s.error.as_ref().filter(|e| e.at.as_deref() == Some(&b.id)) {
        c = c.child(
            text(&e.text)
                .font(look.page.text.note)
                .color(look.holds)
                .wrap()
                .key(format!("pick-error-{}", b.id)),
        );
    }
    place(s, c, look)
}

/// An option: its letter, its label when that is more than the letter, its text and «рекомендую».
fn option(s: &Window, b: &Block, dec: &Decision, i: usize, chosen: bool, look: Look) -> El {
    let o = &dec.options[i];
    let named = option_row::short(&o.label);
    let key = format!("opt-{}-{i}", b.id);
    let (full, on) = option_row::state(s, b, &key, chosen);
    let letter = match named {
        true => colored(
            s,
            b,
            dec,
            (PartKind::OptionLabel, Some(i)),
            option_row::ink(full, look),
            look,
        )
        .w_fit(),
        false => option_row::sign(i, full, look).key(format!("letter-{}-{i}", b.id)),
    };
    let mut words = col().gap(look.page.space.tight);
    if !named {
        words = words.child(part(s, b, dec, PartKind::OptionLabel, Some(i), look));
    }
    if !o.text.trim().is_empty() {
        words = words.child(part(s, b, dec, PartKind::OptionText, Some(i), look));
    }
    let circle = option_row::circle(letter, full, look);
    let after = option_row::recommended(b, dec, i, look);
    let mut r = option_row::option_row(key, on, circle, words, after, look)
        .cursor(rune::Cursor::Pointer)
        .a11y_selected(chosen)
        .label(format!("{}: {}", o.label, o.text));
    if chosen {
        r = r.child(el().size(0.0, 0.0).key(format!("chosen-{}-{i}", b.id)));
    }
    let (id, base) = (b.id.clone(), b.content_version());
    r.on_pressing_change(|s: &mut Window, down, _: &mut Tx| s.dragged &= !down)
        .on_press(move |s: &mut Window, tx: &mut Tx| s.press_option(&id, i, base, tx))
}

/// The saved own answer with its «Изменить», or the row that opens its field.
fn own(s: &Window, b: &Block, dec: &Decision, look: Look) -> El {
    if dec.own.is_none() {
        return crate::pick::own(s, b, dec, look);
    }
    let id = b.id.clone();
    let edit = Button::new(look.tr("own_edit"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut Window, tx: &mut Tx| {
            s.open_editor(&id, Writes::Own, tx);
        })
        .build(look.k)
        .key(format!("own-edit-{}", b.id));
    let words = col().child(part(s, b, dec, PartKind::Own, None, look));
    let key = format!("own-{}", b.id);
    let (full, on) = option_row::state(s, b, &key, true);
    let circle = option_row::pencil(full, look);
    option_row::option_row(key, on, circle, words, Some(edit), look)
        .child(el().size(0.0, 0.0).key(format!("own-chosen-{}", b.id)))
}

/// One part as Markdown in the page's body text: its words can be selected, the quotes of its
/// open threads are painted, wide tables and code scroll inside it.
fn part(s: &Window, b: &Block, dec: &Decision, kind: PartKind, option: Option<usize>, look: Look) -> El {
    colored(s, b, dec, (kind, option), look.k.c.text_base, look).w_full()
}

/// [`part`] in `color`, as wide as its words.
fn colored(s: &Window, b: &Block, dec: &Decision, at: (PartKind, Option<usize>), color: Color, look: Look) -> El {
    let (kind, option) = at;
    let at = Drawn {
        block: b.id.clone(),
        kind,
        option,
    };
    let src = at.text(dec).unwrap_or_default();
    let ty = &look.page.text;
    let in_circle = kind == PartKind::OptionLabel && option_row::short(src);
    let font = if in_circle { ty.small_strong } else { ty.body };
    let style = MarkdownStyle::from_kit(look.k).body_font(font).text(color);
    let md = markdown(src).scroll_wide(true).wrap_anywhere(true).style(style);
    let field = field(&at, dec);
    let coming = s.motion.coming(&at.key(), src, look);
    let mut marks = field.as_ref().map(|f| search::marks(s, f)).unwrap_or_default();
    marks.extend(coming.as_ref().and_then(|c| c.light(look)));
    let words = Words {
        spot: Spot::Part(at.clone()),
        src,
        signs: signs(s, b, &at, src),
        marks,
        hit: field.as_ref().and_then(|f| s.hit_in(f)),
        coming,
        color,
    };
    // Its words are in the page's one selection, not in one of their own: a drag into another
    // part takes words of both, so the window can say that it is no question.
    let md = media::draw(s, md, words, look, |md| {
        crate::links::wire(md, look.accent)
            .build(look.k)
            .selection_group(false)
            .key(at.key())
    });
    let ids = beside::quotes(s, b, Some(&at)).into_iter().map(|(t, _)| t.id.clone());
    beside::follow(s, md, &at.key(), ids.collect())
}

/// The name a part has in the search.
fn field(at: &Drawn, dec: &Decision) -> Option<Field> {
    let id = at.block.clone();
    let option = at
        .option
        .and_then(|i| Some((dec.options.get(i)?.label.clone(), nth(dec, i))));
    Some(match (at.kind, option) {
        (PartKind::Question, _) => Field::Question(id),
        (PartKind::OptionLabel, Some((label, n))) => Field::Label(id, label, n),
        (PartKind::OptionText, Some((label, n))) => Field::Words(id, label, n),
        (PartKind::Own, _) => Field::Own(id),
        (PartKind::Reason, _) => Field::Reason(id),
        _ => return None,
    })
}

/// The quotes of a part's open threads, the one of the question being written, and its changed
/// words. A thread with no part is on the answer's words, so it shows there.
fn signs(s: &Window, b: &Block, at: &Drawn, src: &str) -> Signs {
    let mut out = s.changed_words(&b.id, Some(at));
    let threads = beside::quotes(s, b, Some(at)).into_iter();
    out.extend(threads.map(|(t, r)| (byte_range(src, r), Sign::Quote(t.id.clone()))));
    let written = s.composer.as_ref().filter(|c| c.block == b.id);
    let written = written.and_then(|c| c.words.as_ref());
    let moved = s.beside.moving.as_ref().and_then(|m| m.in_part(b));
    for words in written.into_iter().chain(moved) {
        if let Ok((option, a)) = words.find(b)
            && (words.part, option) == (at.kind, at.option)
        {
            out.push((byte_range(src, a.start..a.end), Sign::Written));
        }
    }
    out
}
