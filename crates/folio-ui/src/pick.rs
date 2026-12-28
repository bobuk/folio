//! A decision as option rows (SPEC §7): a click picks; the recommended option is marked; one
//! that waits for the person is highlighted with the reason. Ported from CM.app's pill and list
//! (`draft/pick.rs`), open in the text instead of a popover. A host that takes questions on the
//! parts of a decision gets [`crate::decision`] instead.

use folio_core::{Author, Block, Decision, DecisionOption, WaitReason};
use folio_look::Surface;
use rune::{El, Tx, col, el, row};

use crate::agent;
use crate::edit::{self, Writes};
use crate::icons;
use crate::look::Look;
use crate::navigation::place;
use crate::say::text;
use crate::search::{self, Field, nth};
use crate::win::Window;

/// The size of the check, and of its empty room.
pub(crate) const CHECK: f32 = 12.0;

fn reason_key(w: WaitReason) -> &'static str {
    match w {
        WaitReason::Irreversible => "waits_irreversible",
        WaitReason::Scope => "waits_scope",
        WaitReason::NoRecommendation => "waits_norec",
    }
}

/// Who stands behind the decision now (CM's pill): it waits for the person, the person chose,
/// or the agent did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Waits,
    You,
    Agent,
}

/// The pill saying who stands behind the decision, and what the agent does about the choice.
pub(crate) fn standing(s: &Window, b: &Block, dec: &Decision, look: Look) -> Option<El> {
    let who = if dec.holds() {
        Who::Waits
    } else if !dec.answered() {
        return None;
    } else if dec.decided_by == Author::Person {
        Who::You
    } else {
        Who::Agent
    };
    let mut r = row().w_full().selection_group(true).child(pill(b, dec, who, look));
    if let Some(step) = agent::step(s, b, dec, look) {
        r = r.gap(look.page.space.inline).items_center().child(step);
    }
    Some(r)
}

/// A decision: its question, CM's pill saying who stands behind it, the options as the rows of
/// CM's list (open in the text, a press picks), the agent's reason.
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
    let mut list = look
        .page
        .decision
        .on(col().key(format!("options-{}", b.id)).w_full().gap(space.tight));
    for (i, o) in dec.options.iter().enumerate() {
        list = list.child(option(s, b, dec, i, o, current == Some(i), look));
    }
    list = list.child(own(s, b, dec, look));
    if !dec.reason.is_empty() {
        let reason = text(&dec.reason)
            .font(ty.note)
            .color(k.c.text_faint)
            .wrap()
            .px(look.page.option.padding[0])
            .pt(space.lines)
            .pb(space.tight);
        list = list.child(search::paint(s, reason, &Field::Reason(b.id.clone()), k));
    }
    c = c.child(list);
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

/// CM's pill: a capsule in the colour of who stands behind the decision.
fn pill(b: &Block, dec: &Decision, who: Who, look: Look) -> El {
    let k = look.k;
    let (fill, line, ink, sign, words) = match who {
        Who::Waits => (
            look.holds.alpha(0.14),
            look.holds,
            k.c.text_strong,
            Some(icons::ic(&icons::WARN, CHECK, look.holds)),
            dec.waits
                .map(|w| format!("{} · {}", look.tr("waits"), look.tr(reason_key(w))))
                .unwrap_or_else(|| look.tr("waits")),
        ),
        Who::You => (
            look.page.choice.alpha(0.14),
            look.page.choice.alpha(0.6),
            k.c.text_strong,
            Some(icons::ic(&icons::CHECK, CHECK, look.page.choice)),
            look.tr("chosen_by_you"),
        ),
        Who::Agent => (
            k.c.layer_02,
            k.c.border_weak,
            k.c.text_base,
            None,
            look.tr("chosen_by_agent"),
        ),
    };
    let space = &look.page.space;
    let key = if who == Who::Waits { "waits" } else { "who" };
    let mut r = row()
        .key(format!("{key}-{}", b.id))
        .gap(space.inline)
        .items_center()
        .px(space.pill[0])
        .py(space.pill[1])
        .radius(999.0)
        .fill(fill)
        .border(1.0, line)
        .max_w(560.0)
        .min_w(0.0);
    if let Some(sign) = sign {
        r = r.child(sign);
    }
    r.child(
        text(words)
            .font(look.page.text.small_strong)
            .selection_color(look.k.selection())
            .color(ink)
            .truncate()
            .shrink(),
    )
}

/// One option row of CM's list: a check for the current one, the label, «рекомендую», and its
/// words; a press picks it.
fn option(s: &Window, b: &Block, dec: &Decision, i: usize, o: &DecisionOption, chosen: bool, look: Look) -> El {
    let k = look.k;
    let (label, words) = (&o.label, &o.text);
    let field = |f: fn(String, String, usize) -> Field| f(b.id.clone(), label.clone(), nth(dec, i));
    let (ty, space) = (&look.page.text, &look.page.space);
    let mut head = row()
        .w_full()
        .gap(space.inline)
        .items_center()
        .child(check(chosen, look))
        .child(search::paint(
            s,
            text(label).font(ty.small_strong).color(k.c.text_strong).wrap().shrink(),
            &field(Field::Label),
            k,
        ));
    if dec.recommended == Some(i) {
        head = head.child(
            crate::say::label(look.tr("recommended"))
                .font(ty.note)
                .color(look.page.choice)
                .key(format!("rec-{}-{i}", b.id)),
        );
    }
    let (id, base) = (b.id.clone(), b.content_version());
    row_box(chosen || s.waits_on(&b.id, i), look)
        .on(col().key(format!("opt-{}-{i}", b.id)).w_full().gap(space.tight))
        .cursor(rune::Cursor::Pointer)
        .label(format!("{label}: {words}"))
        .child(head)
        .child(search::paint(
            s,
            text(words)
                .font(ty.note)
                .color(k.c.text_muted)
                .wrap()
                .pl(CHECK + space.inline),
            &field(Field::Words),
            k,
        ))
        // After the time of a double click: that one selects a word, as a drag does.
        .on_press(move |s: &mut Window, tx: &mut Tx| s.press_option(&id, i, base, tx))
}

/// The box of an option's row: the look's for the chosen one, the same room for the rest.
pub(crate) fn row_box(chosen: bool, look: Look) -> Surface {
    let s = look.page.option;
    if chosen { s } else { s.clear() }
}

/// The row of the own answer (CM's «Свой вариант…»): the answer with a check when there is
/// one; a press opens its field.
pub(crate) fn own(s: &Window, b: &Block, dec: &Decision, look: Look) -> El {
    let k = look.k;
    let (words, color) = match &dec.own {
        Some(own) => (text(own), k.c.text_base),
        None => (crate::say::label(look.tr("own_more")), k.c.text_muted),
    };
    let r = row()
        .key(format!("own-{}", b.id))
        .w_full()
        .gap(look.page.space.inline)
        .items_center();
    let mut r = row_box(dec.own.is_some(), look)
        .on(r)
        .cursor(rune::Cursor::Pointer)
        .label(look.tr("own_label"))
        .child(check(dec.own.is_some(), look));
    if dec.own.is_some() {
        r = r.child(el().size(0.0, 0.0).key(format!("own-chosen-{}", b.id)));
    }
    let id = b.id.clone();
    r.child(search::paint(
        s,
        words
            .font(look.page.text.small)
            .color(color)
            .wrap()
            .grow(1.0)
            .min_w(0.0),
        &Field::Own(b.id.clone()),
        k,
    ))
    .on_press(move |s: &mut Window, tx: &mut Tx| {
        s.open_editor(&id, Writes::Own, tx);
    })
}

/// A check mark for the current row, or the same room empty.
pub(crate) fn check(on: bool, look: Look) -> El {
    if on {
        icons::ic(&icons::CHECK, CHECK, look.page.choice)
    } else {
        el().size(CHECK, CHECK)
    }
}
