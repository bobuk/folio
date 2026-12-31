//! A decision as option rows (SPEC §7): a click picks; the recommended option is marked; one
//! that waits for the person says so with the reason. A host that takes questions on the parts of a
//! decision gets [`crate::decision`] instead.

use folio_core::{Block, Decision, DecisionOption};
use rune::{El, Tx, col, el};

use crate::edit::{self, Writes};
use crate::look::Look;
use crate::navigation::place;
use crate::option_row::{self, standing};
use crate::say::text;
use crate::search::{self, Field, nth};
use crate::win::Window;

/// A decision: its question, who stands behind it, the options as rows (a press picks), the agent's
/// reason.
pub fn decision(s: &Window, b: &Block, dec: &Decision, look: Look) -> El {
    let k = look.k;
    let (ty, space) = (&look.page.text, &look.page.space);
    let mut c = col()
        .key(format!("decision-{}", b.id))
        .w_full()
        .gap(space.block)
        .child(search::paint(
            s,
            text(&dec.question).font(ty.small_strong).color(k.c.text_strong).wrap(),
            &Field::Question(b.id.clone()),
            k,
        ));
    c = c.children(standing(s, b, dec, look));
    let current = dec.chosen.filter(|_| dec.own.is_none());
    let rows = dec.options.iter().enumerate();
    let rows = rows.map(|(i, o)| option(s, b, dec, i, o, current == Some(i), look));
    c = c.child(option_row::list(
        s,
        b,
        look,
        rows.chain([own(s, b, dec, look)]).collect(),
    ));
    if !dec.reason.is_empty() {
        let reason = text(&dec.reason).font(ty.small).color(k.c.text_muted).wrap();
        let reason = reason.key(format!("reason-{}", b.id));
        c = c.child(search::paint(s, reason, &Field::Reason(b.id.clone()), k));
    }
    if let Some(e) = s.editor_on(&b.id, Writes::Own) {
        return place(s, c.child(edit::editor(s, e, dec.own.clone(), look)), look);
    }
    if let Some(e) = s.error.as_ref().filter(|e| e.at.as_deref() == Some(&b.id)) {
        c = c.child(
            text(&e.text)
                .font(ty.note)
                .color(look.holds)
                .wrap()
                .key(format!("pick-error-{}", b.id)),
        );
    }
    place(s, c, look)
}

/// One option: its letter, its words and «рекомендую»; a press picks it.
fn option(s: &Window, b: &Block, dec: &Decision, i: usize, o: &DecisionOption, chosen: bool, look: Look) -> El {
    let k = look.k;
    let ty = &look.page.text;
    let field = |f: fn(String, String, usize) -> Field| f(b.id.clone(), o.label.clone(), nth(dec, i));
    let name = |color| {
        let name = text(&o.label).font(ty.small_strong).color(color).wrap();
        search::paint(s, name, &field(Field::Label), k)
    };
    let named = option_row::short(&o.label);
    let key = format!("opt-{}-{i}", b.id);
    let (full, on) = option_row::state(s, b, &key, chosen);
    let letter = match named {
        true => name(option_row::ink(full, look)),
        false => option_row::sign(i, full, look).key(format!("letter-{}-{i}", b.id)),
    };
    let mut words = col().gap(look.page.space.tight);
    if !named {
        words = words.child(name(k.c.text_strong));
    }
    if !o.text.is_empty() {
        let said = text(&o.text).font(ty.body).color(k.c.text_base).wrap();
        words = words.child(search::paint(s, said, &field(Field::Words), k));
    }
    let circle = option_row::circle(letter, full, look);
    let after = option_row::recommended(b, dec, i, look);
    let (id, base) = (b.id.clone(), b.content_version());
    option_row::option_row(key, on, circle, words, after, look)
        .cursor(rune::Cursor::Pointer)
        .a11y_selected(chosen)
        .label(format!("{}: {}", o.label, o.text))
        // After the time of a double click: that one selects a word, as a drag does.
        .on_pressing_change(|s: &mut Window, down, _: &mut Tx| s.dragged &= !down)
        .on_press(move |s: &mut Window, tx: &mut Tx| s.press_option(&id, i, base, tx))
}

/// The row of the own answer («Свой вариант…»): the answer when there is one; a press opens its
/// field.
pub(crate) fn own(s: &Window, b: &Block, dec: &Decision, look: Look) -> El {
    let k = look.k;
    let (words, color) = match &dec.own {
        Some(own) => (text(own), k.c.text_base),
        None => (crate::say::label(look.tr("own_more")), k.c.text_muted),
    };
    let words = words.font(look.page.text.body).color(color).wrap();
    let words = search::paint(s, words, &Field::Own(b.id.clone()), k);
    let key = format!("own-{}", b.id);
    let (full, boxed) = option_row::state(s, b, &key, dec.own.is_some());
    let circle = option_row::pencil(full, look);
    let mut r = option_row::option_row(key, boxed, circle, words, None, look)
        .cursor(rune::Cursor::Pointer)
        .label(look.tr("own_label"));
    if dec.own.is_some() {
        r = r.child(el().size(0.0, 0.0).key(format!("own-chosen-{}", b.id)));
    }
    let id = b.id.clone();
    r.on_press(move |s: &mut Window, tx: &mut Tx| {
        s.open_editor(&id, Writes::Own, tx);
    })
}
