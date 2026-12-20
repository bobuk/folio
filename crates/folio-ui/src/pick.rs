//! A decision as option rows (SPEC §7): a click picks; the recommended option is marked; one
//! that waits for the person is highlighted with the reason. Ported from CM.app's pill and list,
//! open in the text instead of a popover.

use folio_core::{Author, Block, Decision, WaitReason};
use rune::{El, col, el, row, text};

use crate::look::Look;
use crate::win::Window;

fn reason_key(w: WaitReason) -> &'static str {
    match w {
        WaitReason::Irreversible => "waits_irreversible",
        WaitReason::Scope => "waits_scope",
        WaitReason::NoRecommendation => "waits_norec",
    }
}

pub fn decision(s: &Window, b: &Block, dec: &Decision, look: Look) -> El {
    let k = look.k;
    let waits = dec.holds();
    let mut c = col()
        .key(format!("decision-{}", b.id))
        .w_full()
        .gap(4.0)
        .padding(10.0)
        .radius(10.0)
        .fill(if waits { look.holds.alpha(0.08) } else { k.c.layer_01 })
        .border(1.0, if waits { look.holds } else { k.c.border_weak });
    if waits {
        let why = dec
            .waits
            .map(|w| format!("{} · {}", look.tr("waits"), look.tr(reason_key(w))))
            .unwrap_or_else(|| look.tr("waits"));
        c = c.child(
            text(why)
                .font(k.ty.text_xsmall_medium)
                .color(look.holds)
                .key(format!("waits-{}", b.id)),
        );
    }
    c = c.child(
        text(&dec.question)
            .font(k.ty.small_medium)
            .color(k.c.text_strong)
            .wrap()
            .pb(4.0),
    );
    let current = dec.chosen.filter(|_| dec.own.is_none());
    for (i, o) in dec.options.iter().enumerate() {
        c = c.child(option(
            b,
            i,
            &o.label,
            &o.text,
            current == Some(i),
            dec.recommended == Some(i),
            look,
        ));
    }
    if let Some(own) = &dec.own {
        c = c.child(
            row()
                .w_full()
                .gap(8.0)
                .px(8.0)
                .py(6.0)
                .radius(6.0)
                .fill(k.c.layer_02)
                .child(dot(true, look))
                .child(
                    text(own)
                        .font(k.ty.small)
                        .color(k.c.text_base)
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        );
    }
    if dec.answered() && !waits {
        let who = if dec.decided_by == Author::Person {
            "chosen_by_you"
        } else {
            "chosen_by_agent"
        };
        c = c.child(text(look.tr(who)).font(k.ty.text_xsmall).color(k.c.text_muted).pt(2.0));
    }
    if !dec.reason.is_empty() {
        c = c.child(text(&dec.reason).font(k.ty.text_xsmall).color(k.c.text_faint).wrap());
    }
    if let Some(e) = s.error.as_ref().filter(|e| e.at.as_deref() == Some(&b.id)) {
        c = c.child(
            text(&e.text)
                .font(k.ty.text_xsmall)
                .color(look.gone)
                .wrap()
                .key(format!("pick-error-{}", b.id)),
        );
    }
    c
}

/// One option row: a dot (filled when chosen), the label and its words; a press picks it.
fn option(b: &Block, i: usize, label: &str, words: &str, chosen: bool, recommended: bool, look: Look) -> El {
    let k = look.k;
    let mut head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(dot(chosen, look))
        .child(text(label).font(k.ty.small_medium).color(k.c.text_strong).shrink());
    if recommended {
        head = head.child(
            text(look.tr("recommended"))
                .font(k.ty.text_xsmall_medium)
                .color(k.c.info.fg)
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
        .child(text(words).font(k.ty.small).color(k.c.text_base).wrap().pl(20.0))
        .on_press(move |s: &mut Window| s.pick(&id, i))
}

/// A round mark: filled for the chosen option.
fn dot(on: bool, look: Look) -> El {
    let k = look.k;
    let ring = el()
        .size(12.0, 12.0)
        .radius(6.0)
        .border(1.5, if on { look.accent } else { k.c.border_base });
    if on { ring.fill(look.accent) } else { ring }
}
