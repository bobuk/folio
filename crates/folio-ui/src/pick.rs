//! A decision as option rows (SPEC §7): a click picks; the recommended option is marked; one
//! that waits for the person is highlighted with the reason. Ported from CM.app's pill and list
//! (`draft/pick.rs`), open in the text instead of a popover.

use folio_core::{Author, Block, Decision, WaitReason};
use rune::{El, Tx, col, el, row, text};

use crate::edit::{self, Writes};
use crate::icons;
use crate::look::Look;
use crate::win::Window;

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

/// A decision: its question, CM's pill saying who stands behind it, the options as the rows of
/// CM's list (open in the text, a press picks), the agent's reason.
pub fn decision(s: &Window, b: &Block, dec: &Decision, look: Look) -> El {
    let k = look.k;
    let who = if dec.holds() {
        Some(Who::Waits)
    } else if !dec.answered() {
        None
    } else if dec.decided_by == Author::Person {
        Some(Who::You)
    } else {
        Some(Who::Agent)
    };
    let mut c = col().key(format!("decision-{}", b.id)).w_full().gap(6.0).child(
        text(&dec.question)
            .font(k.ty.small_medium)
            .color(k.c.text_strong)
            .wrap(),
    );
    if let Some(who) = who {
        c = c.child(row().w_full().child(pill(b, dec, who, look)));
    }
    let current = dec.chosen.filter(|_| dec.own.is_none());
    let mut list = col()
        .key(format!("options-{}", b.id))
        .w_full()
        .gap(2.0)
        .padding(4.0)
        .radius(10.0)
        .fill(k.c.layer_01);
    for (i, o) in dec.options.iter().enumerate() {
        list = list.child(option(
            b,
            i,
            &o.label,
            &o.text,
            current == Some(i),
            dec.recommended == Some(i),
            look,
        ));
    }
    list = list.child(own(b, dec, look));
    if !dec.reason.is_empty() {
        list = list.child(
            text(&dec.reason)
                .font(k.ty.text_xsmall)
                .color(k.c.text_faint)
                .wrap()
                .px(8.0)
                .pt(4.0)
                .pb(2.0),
        );
    }
    c = c.child(list);
    if let Some(e) = s.editor_on(&b.id, Writes::Own) {
        return c.child(edit::editor(s, e, dec.own.clone(), look));
    }
    if let Some(e) = s.error.as_ref().filter(|e| e.at.as_deref() == Some(&b.id)) {
        c = c.child(
            text(&e.text)
                .font(k.ty.text_xsmall)
                .color(look.holds)
                .wrap()
                .key(format!("pick-error-{}", b.id)),
        );
    }
    c
}

/// CM's pill: a capsule in the colour of who stands behind the decision.
fn pill(b: &Block, dec: &Decision, who: Who, look: Look) -> El {
    let k = look.k;
    let (fill, line, ink, sign, words) = match who {
        Who::Waits => (
            look.holds.alpha(0.14),
            look.holds,
            k.c.text_strong,
            Some(icons::ic(&icons::WARN, 12.0, look.holds)),
            dec.waits
                .map(|w| format!("{} · {}", look.tr("waits"), look.tr(reason_key(w))))
                .unwrap_or_else(|| look.tr("waits")),
        ),
        Who::You => (
            look.accent.alpha(0.14),
            look.accent.alpha(0.6),
            k.c.text_strong,
            Some(icons::ic(&icons::CHECK, 12.0, look.accent)),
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
    let key = if who == Who::Waits { "waits" } else { "who" };
    let mut r = row()
        .key(format!("{key}-{}", b.id))
        .gap(6.0)
        .items_center()
        .px(10.0)
        .py(4.0)
        .radius(999.0)
        .fill(fill)
        .border(1.0, line)
        .max_w(560.0)
        .min_w(0.0);
    if let Some(sign) = sign {
        r = r.child(sign);
    }
    r.child(text(words).font(k.ty.small_medium).color(ink).truncate().shrink())
}

/// One option row of CM's list: a check for the current one, the label, «рекомендую», and its
/// words; a press picks it.
fn option(b: &Block, i: usize, label: &str, words: &str, chosen: bool, recommended: bool, look: Look) -> El {
    let k = look.k;
    let mut head = row().w_full().gap(6.0).items_center().child(check(chosen, look)).child(
        text(label)
            .font(k.ty.small_medium)
            .color(k.c.text_strong)
            .wrap()
            .shrink(),
    );
    if recommended {
        head = head.child(
            text(look.tr("recommended"))
                .font(k.ty.text_xsmall)
                .color(look.accent)
                .key(format!("rec-{}-{i}", b.id)),
        );
    }
    let id = b.id.clone();
    col()
        .key(format!("opt-{}-{i}", b.id))
        .w_full()
        .gap(2.0)
        .px(8.0)
        .py(6.0)
        .radius(6.0)
        .fill(if chosen { k.c.layer_02 } else { rune::Color::TRANSPARENT })
        .cursor(rune::Cursor::Pointer)
        .label(format!("{label}: {words}"))
        .child(head)
        .child(text(words).font(k.ty.text_xsmall).color(k.c.text_muted).wrap().pl(18.0))
        .on_press(move |s: &mut Window| s.pick(&id, i))
}

/// The row of the own answer (CM's «Свой вариант…»): the answer with a check when there is
/// one; a press opens its field.
fn own(b: &Block, dec: &Decision, look: Look) -> El {
    let k = look.k;
    let (words, color) = match &dec.own {
        Some(own) => (own.clone(), k.c.text_base),
        None => (look.tr("own_more"), k.c.text_muted),
    };
    let mut r = row()
        .key(format!("own-{}", b.id))
        .w_full()
        .gap(6.0)
        .items_center()
        .px(8.0)
        .py(6.0)
        .radius(6.0)
        .fill(if dec.own.is_some() {
            k.c.layer_02
        } else {
            rune::Color::TRANSPARENT
        })
        .cursor(rune::Cursor::Pointer)
        .label(look.tr("own_label"))
        .child(check(dec.own.is_some(), look));
    if dec.own.is_some() {
        r = r.child(el().size(0.0, 0.0).key(format!("own-chosen-{}", b.id)));
    }
    let id = b.id.clone();
    r.child(text(words).font(k.ty.small).color(color).wrap().grow(1.0).min_w(0.0))
        .on_press(move |s: &mut Window, tx: &mut Tx| {
            s.open_editor(&id, Writes::Own, tx);
        })
}

/// A check mark for the current row, or the same room empty.
fn check(on: bool, look: Look) -> El {
    if on {
        icons::ic(&icons::CHECK, 12.0, look.accent)
    } else {
        el().size(12.0, 12.0)
    }
}
