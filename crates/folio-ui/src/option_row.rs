//! The rows of a decision (SPEC §7), the same for both ways its words are drawn
//! ([`crate::decision`], [`crate::pick`]): a letter in a circle, the words, and «рекомендую» after
//! them. The circle of the current answer is full. The rows have no common ground and no frame.

use folio_core::{Author, Block, Decision};
use folio_look::Surface;
use rune::{Color, El, Transition, col, el, row};

use crate::agent;
use crate::blockers::reason_key;
use crate::icons;
use crate::look::Look;
use crate::motion::see;
use crate::say::{label, text};
use crate::win::Window;

/// The least size of the circle.
const CIRCLE: f32 = 20.0;

/// The label is a letter or a number: it stands in the circle itself.
pub(crate) fn short(label: &str) -> bool {
    let label = label.trim();
    (1..=2).contains(&label.chars().count()) && label.chars().all(char::is_alphanumeric)
}

/// The letter of option `i` whose label is longer: a, b … z, then numbers.
pub(crate) fn letter(i: usize) -> String {
    match u8::try_from(i) {
        Ok(n) if n < 26 => char::from(b'a' + n).to_string(),
        _ => (i + 1).to_string(),
    }
}

/// The colour of what is in a circle that is so full, from 0 to 1.
pub(crate) fn ink(full: f32, look: Look) -> Color {
    match full {
        0.0 => look.k.c.text_base,
        1.0 => look.t.bg,
        part => look.k.c.text_base.mix(look.t.bg, part),
    }
}

/// The circle of a row, so full, with `inside` in its middle.
pub(crate) fn circle(inside: El, full: f32, look: Look) -> El {
    let size = look.page.text.body.line_px().max(CIRCLE);
    let round = || el().size(size, size).min_w(size).radius(size / 2.0);
    let c = round().center();
    match full {
        0.0 => c.border(1.2, look.k.c.text_muted).child(inside),
        1.0 => c.fill(look.page.choice).child(inside),
        part => {
            let fill = round().absolute(0.0, 0.0).fill(look.page.choice);
            c.border(1.2, look.k.c.text_muted)
                .child(fill.scale(0.3 + 0.7 * part).opacity(part))
                .child(inside)
        }
    }
}

/// How full the circle of the row `key` is, and whether the row has the box of the current answer:
/// not while the box is on its way there.
pub(crate) fn state(s: &Window, b: &Block, key: &str, chosen: bool) -> (f32, bool) {
    let boxed = see::row_of(s, b).is_some_and(|row| row == key);
    (
        s.motion.fullness(key, chosen),
        boxed && s.motion.seen.sliding(&b.id).is_none(),
    )
}

/// A letter that is no part of the document's words.
pub(crate) fn sign(i: usize, full: f32, look: Look) -> El {
    label(letter(i))
        .font(look.page.text.small_strong)
        .color(ink(full, look))
}

/// The box of a row: the look's for the current answer, the same room for the rest.
pub(crate) fn row_box(on: bool, look: Look) -> Surface {
    let s = look.page.option;
    if on { s } else { s.clear() }
}

/// A row: its circle and its words, whose first line is on the middle of the circle. `after`
/// stands behind the words, or on a line of its own when they leave it no room.
pub(crate) fn option_row(key: String, on: bool, circle: El, words: El, after: Option<El>, look: Look) -> El {
    let space = &look.page.space;
    let line = look.page.text.body.line_px();
    let words = row()
        .grow(1.0)
        .min_w(0.0)
        .flex_wrap()
        .gap(space.inline)
        .items_start()
        .pt(((CIRCLE - line) / 2.0).max(0.0))
        .child(words.min_w(0.0).shrink())
        .children(after.map(|e| row().h(line).items_center().child(e)));
    let r = row().key(key).w_full().gap(space.apart).items_start();
    row_box(on, look).on(r).child(circle).child(words)
}

/// The list of the rows: their circles stand under the first letter of the question. The box of the
/// current answer lies under them while it goes from row to row.
pub(crate) fn list(s: &Window, b: &Block, look: Look, rows: Vec<El>) -> El {
    let space = &look.page.space;
    let out = look.page.option.padding[0].min(space.block_inset);
    let sliding = s.motion.seen.sliding(&b.id).map(|[y, h]| {
        let e = el().key(format!("box-{}", b.id)).absolute(0.0, y).w_full();
        row_box(true, look).on(e).h(h).transition(Transition::none()).inert()
    });
    let c = col().key(format!("options-{}", b.id)).gap(space.tight);
    let c = c.children(sliding).children(rows);
    row().w_full().child(c.grow(1.0).min_w(0.0).ml(-out))
}

/// «Рекомендую», after the words of the option the agent advises.
pub(crate) fn recommended(b: &Block, dec: &Decision, i: usize, look: Look) -> Option<El> {
    (dec.recommended == Some(i)).then(|| {
        label(look.tr("recommended"))
            .font(look.page.text.note)
            .color(look.page.choice)
            .key(format!("rec-{}-{i}", b.id))
    })
}

/// The words of who stands behind the decision: it waits for the person and why, the person chose
/// and what the agent did about it, or the agent chose.
pub(crate) fn standing(s: &Window, b: &Block, dec: &Decision, look: Look) -> Option<El> {
    let (key, color, words) = if dec.holds() {
        let why = dec.waits.map(|w| look.tr(reason_key(w)));
        let words = std::iter::once(look.tr("waits")).chain(why);
        ("waits", look.holds, words.collect::<Vec<_>>().join(" · "))
    } else if !dec.answered() {
        return None;
    } else {
        let who = match dec.decided_by {
            Author::Person => "chosen_by_you",
            _ => "chosen_by_agent",
        };
        ("who", look.k.c.text_muted, look.tr(who))
    };
    let words = text(words)
        .font(look.page.text.small)
        .color(color)
        .wrap()
        .shrink()
        .key(format!("{key}-{}", b.id));
    let r = row()
        .w_full()
        .selection_group(true)
        .gap(look.page.space.inline)
        .items_center()
        .child(words);
    Some(r.children(agent::step(s, b, dec, look)))
}

/// The circle of the own answer: a pencil.
pub(crate) fn pencil(full: f32, look: Look) -> El {
    circle(icons::ic(&icons::CHANGED, 12.0, ink(full, look)), full, look)
}
