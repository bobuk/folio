//! A decision whose question, options, own answer and reason are Markdown a question can be
//! asked about (SPEC §7, [`crate::Host::decision_parts`]). An option is chosen by one click on
//! its row; a drag or a double click selects words and chooses nothing, so the choice waits
//! until a second click can no longer come. The saved own answer opens by its own button.

use folio_core::{Block, ContentVersion, Decision, Kind, PartKind, byte_range};
use rune::{El, TextSelection, Tx, col, el, row};
use rune_kit::{Button, ButtonVariant, ControlSize, Markdown, MarkdownStyle};

use crate::beside;
use crate::edit::{self, Writes};
use crate::look::Look;
use crate::media::{self, Spot, Words};
use crate::navigation::place;
use crate::pick::{CHECK, check, row_box, standing};
use crate::picked::Drawn;
use crate::say::{label, text};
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
        if clicks > 1 {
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
    let mut list = look
        .page
        .decision
        .on(col().key(format!("options-{}", b.id)).w_full().gap(space.tight));
    for i in 0..dec.options.len() {
        list = list.child(option(s, b, dec, i, current == Some(i), look));
        for kind in [PartKind::OptionLabel, PartKind::OptionText] {
            list = list.children(beside::after(s, b, kind, Some(i), look));
        }
    }
    list = list.child(own(s, b, dec, look));
    list = list.children(beside::after(s, b, PartKind::Own, None, look));
    if !dec.reason.trim().is_empty() {
        list = list.child(
            col()
                .w_full()
                .px(look.page.option.padding[0])
                .pt(space.lines)
                .pb(space.tight)
                .child(part(s, b, dec, PartKind::Reason, None, look)),
        );
        list = list.children(beside::after(s, b, PartKind::Reason, None, look));
    }
    c = c.child(list);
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

/// An option: a check for the current one, its label, «рекомендую», its text.
fn option(s: &Window, b: &Block, dec: &Decision, i: usize, chosen: bool, look: Look) -> El {
    let space = &look.page.space;
    let o = &dec.options[i];
    let mut head = row()
        .w_full()
        .gap(space.inline)
        .items_start()
        .child(sign(chosen, look))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(part(s, b, dec, PartKind::OptionLabel, Some(i), look)),
        );
    if dec.recommended == Some(i) {
        head = head.child(
            label(look.tr("recommended"))
                .font(look.page.text.note)
                .color(look.page.choice)
                .key(format!("rec-{}-{i}", b.id)),
        );
    }
    let mut r = row_box(chosen || s.waits_on(&b.id, i), look)
        .on(col().key(format!("opt-{}-{i}", b.id)).w_full().gap(space.tight))
        .cursor(rune::Cursor::Pointer)
        .label(format!("{}: {}", o.label, o.text))
        .child(head);
    if chosen {
        r = r.child(el().size(0.0, 0.0).key(format!("chosen-{}-{i}", b.id)));
    }
    if !o.text.trim().is_empty() {
        r = r.child(col().w_full().pl(CHECK + space.inline).child(part(
            s,
            b,
            dec,
            PartKind::OptionText,
            Some(i),
            look,
        )));
    }
    let (id, base) = (b.id.clone(), b.content_version());
    r.on_press(move |s: &mut Window, tx: &mut Tx| s.press_option(&id, i, base, tx))
}

/// The check, on the middle of the first line of the words beside it.
fn sign(on: bool, look: Look) -> El {
    let line = look.page.text.body.line_px();
    row().h(line).items_center().child(check(on, look))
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
    let r = row()
        .key(format!("own-{}", b.id))
        .w_full()
        .gap(look.page.space.inline)
        .items_start();
    row_box(true, look)
        .on(r)
        .child(sign(true, look).child(el().size(0.0, 0.0).key(format!("own-chosen-{}", b.id))))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(part(s, b, dec, PartKind::Own, None, look)),
        )
        .child(edit)
}

/// One part as Markdown in the page's body text: its words can be selected, the quotes of its
/// open threads are painted, wide tables and code scroll inside it.
fn part(s: &Window, b: &Block, dec: &Decision, kind: PartKind, option: Option<usize>, look: Look) -> El {
    let at = Drawn {
        block: b.id.clone(),
        kind,
        option,
    };
    let src = at.text(dec).unwrap_or_default();
    let style = MarkdownStyle::from_kit(look.k)
        .body_font(look.page.text.body)
        .text(look.k.c.text_base);
    let md = Markdown::new(src.to_owned())
        .selectable(true)
        .scroll_wide(true)
        .wrap_anywhere(true)
        .style(style);
    let field = field(&at, dec);
    let words = Words {
        spot: Spot::Part(at.clone()),
        src,
        signs: signs(s, b, &at, src),
        marks: field.as_ref().map(|f| search::marks(s, f)).unwrap_or_default(),
        hit: field.as_ref().and_then(|f| s.hit_in(f)),
        color: look.k.c.text_base,
    };
    // Its words are in the page's one selection, not in one of their own: a drag into another
    // part takes words of both, so the window can say that it is no question.
    let md = media::draw(s, md, words, look, |md| {
        crate::links::wire(md, look.accent)
            .build(look.k)
            .selection_group(false)
            .key(at.key())
            .w_full()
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
