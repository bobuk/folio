//! How the changes look: the sign on the margin of a block, the row in the place of a removed one,
//! and the comparison under it. The comparison is only words: an old option in it is not a control.

use folio_core::{ChangeKind, Choice, Reason};
use rune::{Color, El, Icon, Span, TextHighlight, TextStyle, Tx, col, row};
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, ControlSize};

use super::compare::{Chunk, Comparison, OptionPair, Part, Table, Words};
use super::{Gone, Open};
use crate::look::Look;
use crate::navigation::place;
use crate::panels::control;
use crate::places::{Target, place_key};
use crate::say::text;
use crate::suggest::Piece;
use crate::win::Window;
use crate::{agent, icons};

/// The box of the sign on the margin.
const SIGN: f32 = 18.0;
/// The least width of a column of a compared table.
const CELL: f32 = 72.0;

fn color(kind: ChangeKind, look: Look) -> Color {
    match kind {
        ChangeKind::Changed => look.accent,
        ChangeKind::Added => look.new,
        ChangeKind::Removed => look.gone,
    }
}

fn icon(kind: ChangeKind) -> &'static Icon {
    match kind {
        ChangeKind::Changed => &icons::CHANGED,
        ChangeKind::Added => &icons::ADDED,
        ChangeKind::Removed => &icons::REMOVED,
    }
}

/// The key of the words for a kind of change.
fn kind_words(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Changed => "changed",
        ChangeKind::Added => "block_added",
        ChangeKind::Removed => "block_removed",
    }
}

/// The key of the words the outline says about a kind of change.
pub(crate) fn row_words(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Changed => "row_changed",
        ChangeKind::Added => "row_added",
        ChangeKind::Removed => "row_removed",
    }
}

/// The sign of a kind of change, as the outline has it.
pub(crate) fn sign(kind: ChangeKind, look: Look) -> El {
    icons::ic(icon(kind), 12.0, color(kind, look))
}

/// The colour of the left edge of a block with a change that is not read.
pub(crate) fn edge(s: &Window, block: &str, look: Look) -> Option<Color> {
    s.changes.kind(block).map(|k| color(k, look))
}

/// The sign on the margin of a block: it opens and closes the comparison. It stays, pale, while the
/// comparison of a change that is read is open.
pub(crate) fn mark(s: &Window, block: &str, look: Look) -> Option<El> {
    let kind = s.changes.shown(block)?.kind;
    let unread = s.changes.kind(block).is_some();
    let open = s.changes.open.contains_key(block);
    let ink = if unread { color(kind, look) } else { look.k.c.text_faint };
    let does = if open && !unread {
        "compare_hide"
    } else {
        "compare_show"
    };
    let words = format!("{}. {}", look.tr(kind_words(kind)), look.tr(does));
    // In the room beside the page's text; with no such room, over the edge of the block.
    let room = look.page.space.page >= SIGN;
    let left = if room { -(SIGN + 2.0) } else { 0.0 };
    let id = block.to_owned();
    let sign = row()
        .absolute(left, 1.0)
        .size(SIGN, SIGN)
        .items_center()
        .justify_center()
        .radius(4.0)
        .cursor(rune::Cursor::Pointer)
        .help(words.clone())
        .label(words)
        .expanded(open)
        .child(icons::ic(icon(kind), 12.0, ink))
        .on_press(move |s: &mut Window| s.toggle_change(&id));
    Some(control(sign, look).key(format!("mark-{block}")))
}

/// How many blocks have changes that are not read; a press leads to the next one.
pub(crate) fn next_button(s: &Window, look: Look) -> Option<El> {
    let n = s.changes.count();
    let next = || {
        let b = Button::new(look.tf("changes_next", &[("n", &n.to_string())]))
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .help(look.tr("changes_next_help"))
            .on_press(|s: &mut Window, tx: &mut Tx| s.next_change(tx))
            .build(look.k);
        control(b, look).key("changes-next")
    };
    (n > 0).then(next)
}

/// Why the changes cannot be told, or were not taken as read.
pub(crate) fn trouble(s: &Window, look: Look) -> Option<El> {
    let why = s.changes.error.as_ref().or(s.changes.refused.as_ref())?;
    let words = text(look.tf("changes_error", &[("what", why)]));
    let words = words.font(look.page.text.note).color(look.holds).wrap();
    Some(words.key("changes-error"))
}

/// The row where a removed block stood: its heading or its first words.
pub(crate) fn gone(s: &Window, g: &Gone, look: Look) -> El {
    let (k, space) = (look.k, &look.page.space);
    let id = g.block.clone();
    let line = row()
        .key(format!("gone-line-{}", g.block))
        .selection_group(true)
        .w_full()
        .gap(space.inline)
        .items_center()
        .cursor(rune::Cursor::Pointer)
        .child(
            Badge::new(look.tr("block_removed"))
                .variant(BadgeVariant::Subtle)
                .build(k),
        )
        .child(
            text(s.gone_words(g))
                .font(look.page.text.small)
                .color(k.c.text_muted)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .on_press(move |s: &mut Window| s.toggle_change(&id));
    let c = col()
        .key(place_key(&s.snap.document, &Target::Gone(g.block.clone())))
        .w_full()
        .gap(space.block)
        .pl(space.block_inset)
        .border_sides(
            [0.0, 0.0, 0.0, space.mark],
            edge(s, &g.block, look).unwrap_or(Color::TRANSPARENT),
        )
        .children(mark(s, &g.block, look))
        .child(line)
        .children(panel(s, &g.block, look));
    place(s, c, look)
}

/// The open comparison of a block: why it changed, and both versions in one.
pub(crate) fn panel(s: &Window, block: &str, look: Look) -> Option<El> {
    let Open { change, comparison } = s.changes.open.get(block)?;
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let title = match change.kind {
        ChangeKind::Changed => "compare_changed",
        ChangeKind::Added => "compare_added",
        ChangeKind::Removed => "compare_removed",
    };
    let id = block.to_owned();
    let close = Button::new(look.tr("compare_hide"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut Window| s.close_change(&id))
        .build(k);
    let head = row()
        .w_full()
        .gap(space.apart)
        .items_center()
        .child(
            text(look.tr(title))
                .font(ty.note_strong)
                .color(k.c.text_strong)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(control(close, look).key(format!("compare-close-{block}")));
    let mut c = look
        .page
        .suggestion
        .on(col().key(format!("compare-{block}")).w_full().gap(space.block))
        .selection_group(true)
        .child(head);
    if !change.reasons.is_empty() {
        let rows = change.reasons.iter().enumerate();
        c = c.child(
            col()
                .w_full()
                .gap(space.tight)
                .child(label("compare_why", look))
                .children(rows.map(|(n, r)| reason(s, r, format!("reason-{n}-{block}"), look))),
        );
    }
    if !comparison.changed() {
        let same = text(look.tr("compare_same")).font(ty.note).color(k.c.text_muted);
        c = c.child(same.wrap().key(format!("compare-same-{block}")));
    }
    Some(c.children(parts(comparison, block, look)))
}

pub(crate) fn label(key: &str, look: Look) -> El {
    text(look.tr(key))
        .font(look.page.text.note_strong)
        .color(look.k.c.text_muted)
}

/// Why, as the agent said it; one whose source is still in the document leads there.
pub(crate) fn reason(s: &Window, r: &Reason, key: String, look: Look) -> El {
    let (words, to) = said(s, r, look);
    let line = text(words).font(look.page.text.small).wrap();
    let Some(to) = to else {
        return line.color(look.k.c.text_base).key(key);
    };
    let line = line
        .color(look.accent)
        .cursor(rune::Cursor::Pointer)
        .on_press(move |s: &mut Window, tx: &mut Tx| s.go(to.clone(), tx));
    control(line, look).key(key)
}

fn said(s: &Window, r: &Reason, look: Look) -> (String, Option<Target>) {
    let d = &s.snap.document;
    match r {
        Reason::Text(t) => (t.clone(), None),
        Reason::Decision { block, choice, .. } => {
            let (Choice::Option(what) | Choice::Own(what)) = choice;
            if d.block(block).is_none_or(|b| b.content.decision().is_none()) {
                return (look.tf("why_decision_gone", &[("choice", what)]), None);
            }
            let name = agent::name(d, block, s.media.on);
            let words = look.tf("why_decision", &[("what", &name), ("choice", what)]);
            (words, Some(Target::Decision(block.clone())))
        }
        Reason::Instruction(id) => match d.threads.iter().find_map(|t| t.message(id)) {
            Some(m) => {
                let words = look.tf("why_instruction", &[("what", m.text.trim())]);
                (words, Some(Target::Message(id.clone())))
            }
            None => (look.tr("why_instruction_gone"), None),
        },
    }
}

/// Both versions in one, part by part; `block` names the comparison in its keys.
pub(crate) fn parts(c: &Comparison, block: &str, look: Look) -> Vec<El> {
    let (ty, space) = (&look.page.text, &look.page.space);
    let named = |key: &str, body: Vec<El>| col().w_full().gap(space.tight).child(label(key, look)).children(body);
    let one = |p: &Part| {
        let (name, el) = match p {
            Part::Heading(w) => ("heading", words(w, ty.block, look)),
            Part::Text(c) => ("text", col().w_full().gap(space.block).children(chunks(c, look))),
            Part::Question(c) => ("question", named("compare_question", chunks(c, look))),
            Part::Options(all) => {
                let rows = all.iter().enumerate().map(|(i, o)| option(o, i, block, look));
                ("options", named("compare_options", rows.collect()))
            }
            Part::Recommended(w) => (
                "recommended",
                named("compare_recommended", vec![words(w, ty.small, look)]),
            ),
            Part::Choice(w) => ("choice", named("compare_choice", vec![words(w, ty.small, look)])),
            Part::Reason(c) => ("reason", named("compare_reason", chunks(c, look))),
        };
        el.key(format!("compare-{name}-{block}"))
    };
    c.parts.iter().map(one).collect()
}

/// An option as it was and as it is: words, and no control. It is not disabled: Rune asks
/// for no menu of the selected words inside a disabled element.
fn option(o: &OptionPair, i: usize, block: &str, look: Look) -> El {
    let space = &look.page.space;
    let mut c = shade(o.piece, col(), look)
        .key(format!("compare-opt-{i}-{block}"))
        .role("group")
        .label(o.label.line.clone())
        .w_full()
        .gap(space.tight)
        .px(look.page.option.padding[0])
        .py(space.lines)
        .radius(look.page.option.radius)
        .child(words(&o.label, look.page.text.small_strong, look));
    c = c.children(chunks(&o.text, look));
    c
}

fn chunks(all: &[Chunk], look: Look) -> Vec<El> {
    let one = |c: &Chunk| match c {
        Chunk::Words(w) => words(w, look.page.text.small, look),
        Chunk::Table(t) => table(t, look),
    };
    all.iter().map(one).collect()
}

/// Both versions in one text: what went is struck, what came is highlighted.
fn words(w: &Words, font: TextStyle, look: Look) -> El {
    let of = |piece: Piece| {
        let mine = w.pieces.iter().filter(move |(_, p)| *p == piece);
        mine.map(|(r, _)| r.clone())
    };
    let gone = of(Piece::Gone).map(|r| Span::new(r.start, r.end).color(look.gone));
    let new = of(Piece::New).map(|r| Span::new(r.start, r.end).color(look.new));
    let mut spans: Vec<Span> = gone.chain(new).collect();
    spans.sort_by_key(|s| s.start);
    text(&w.line)
        .font(font)
        .color(look.k.c.text_base)
        .wrap()
        .spans(spans)
        .strikes(of(Piece::Gone).map(|r| (r.start, r.end, None)))
        .text_highlights(of(Piece::New).map(|r| TextHighlight::new(r, look.new.alpha(0.16))))
}

/// The quiet fill of a row or a cell that is in one version only.
fn shade(piece: Piece, e: El, look: Look) -> El {
    match piece {
        Piece::Same => e,
        Piece::Gone => e.fill(look.gone.alpha(0.10)),
        Piece::New => e.fill(look.new.alpha(0.10)),
    }
}

fn table(t: &Table, look: Look) -> El {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let line = |i: usize, r: &super::compare::Row| {
        let font = if i == 0 { ty.small_strong } else { ty.small };
        let cells = r.cells.iter().zip(&t.columns).map(move |(w, column)| {
            // A row's own fill is enough for its cells.
            let piece = if r.piece == Piece::Same { *column } else { Piece::Same };
            shade(piece, col(), look)
                .grow(1.0)
                .flex_basis(0.0)
                .min_w(0.0)
                .px(space.inline)
                .py(space.lines)
                .child(words(w, font, look))
        });
        shade(r.piece, row(), look)
            .w_full()
            .border_sides([0.0, 0.0, 0.5, 0.0], k.c.border_weak)
            .children(cells)
    };
    // A table with many columns scrolls sideways.
    let rows = col()
        .w_full()
        .min_w(t.columns.len() as f32 * CELL)
        .children(t.rows.iter().enumerate().map(|(i, r)| line(i, r)));
    col().w_full().min_w(0.0).scroll_x().child(rows)
}
