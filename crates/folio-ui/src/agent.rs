//! What the window says about the agent (SPEC §7): one line at the left of the strip, with a button
//! that copies a request when the agent has to be called back, and the state of each choice on
//! its decision. The states are [`crate::status`]'s.

use std::collections::BTreeSet;

use folio_core::{Author, Block, Decision, Document};
use rune::{El, Tx, row};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::call;
use crate::look::Look;
use crate::motion::Effect;
use crate::say::text;
use crate::status::{self, Line, Step};
use crate::texts;
use crate::win::Window;

/// How far a new note rises to its place.
pub(crate) const NOTE: f32 = 6.0;

/// A block as the person knows it: its heading, its question, else its id. `short`: where code and
/// diagrams are drawn, only the first line of a question with them ([`brief`]).
pub fn name(d: &Document, id: &str, short: bool) -> String {
    let named = d.block(id).and_then(|b| {
        b.heading.clone().or_else(|| {
            b.content.decision().map(|dec| {
                if short {
                    brief(&dec.question)
                } else {
                    dec.question.clone()
                }
            })
        })
    });
    named.map_or_else(|| id.to_owned(), |n| format!("«{n}»"))
}

/// `words` for a list: of code, of a diagram and of anything longer than three lines only the
/// first line, or the list would push the page out of the window.
pub fn brief(words: &str) -> String {
    let fence = |l: &&str| l.starts_with("```") || l.starts_with("~~~");
    let lines = || words.lines().map(str::trim).filter(|l| !l.is_empty());
    if lines().count() <= 3 && !lines().any(|l| fence(&l)) {
        return words.to_owned();
    }
    let first = lines().find(|l| !fence(l)).unwrap_or_default();
    format!("{first} …")
}

fn names(d: &Document, blocks: &[String], short: bool) -> String {
    blocks.iter().map(|b| name(d, b, short)).collect::<Vec<_>>().join(", ")
}

/// `words · more`, or the words alone.
fn with(words: String, more: &str) -> String {
    if more.is_empty() {
        words
    } else {
        format!("{words} · {more}")
    }
}

fn line_words(d: &Document, l: &Line, short: bool, look: Look) -> String {
    let count = |key, n: &usize| look.tf(key, &[("n", &n.to_string())]);
    match l {
        Line::Connecting => look.tr("agent_connecting"),
        Line::Listening => look.tr("agent_listening"),
        Line::Awaiting(n) => count("agent_awaiting", n),
        Line::Working { note, blocks } if blocks.is_empty() => with(look.tr("agent_working"), note),
        Line::Working { note, blocks } => with(look.tf("agent_rewriting", &[("what", &names(d, blocks, short))]), note),
        Line::Busy(n) => count("agent_busy", n),
        Line::Silent(n) => count("agent_silent", n),
        Line::Stopped => look.tr("agent_stopped"),
    }
}

/// The line on a page with no strip (the tasks): it has a row of its own.
pub fn alone(s: &Window, look: Look) -> Option<El> {
    let space = &look.page.space;
    let line = line(s, look)?;
    Some(
        row()
            .w_full()
            .px(space.page)
            .py(space.lines)
            .fill(look.k.c.bg_base)
            .border_sides([0.5, 0.0, 0.0, 0.0], look.k.c.border_weak)
            .child(line),
    )
}

/// The line of the window; `None` when the host watches its agent itself, or after Done.
pub fn line(s: &Window, look: Look) -> Option<El> {
    let run = s.run();
    let l = s.agent_line();
    let k = look.k;
    let (ty, space) = (&look.page.text, &look.page.space);
    // The agent folio started speaks for itself, also after Done, until it ends.
    let calls = run.is_none() && l.as_ref().is_some_and(|l| l.needs_person());
    let words = match (run, &l) {
        (Some(call::Run::Working), Some(l @ Line::Working { .. })) => line_words(&s.snap.document, l, s.media.on, look),
        (Some(r), _) => call::run_words(r, look),
        (None, Some(l)) => line_words(&s.snap.document, l, s.media.on, look),
        (None, None) => return None,
    };
    let why = calls.then(|| call::failure_words(s, look)).flatten();
    let color = if calls { look.holds } else { k.c.text_muted };
    // A run that starts or stops is no work, nor is a program that only listens.
    let works = matches!(l, Some(Line::Working { .. } | Line::Busy(_)))
        && matches!(run, None | Some(call::Run::Working))
        && status::at_work(&s.snap.agent, s.now);
    let words = text(why.unwrap_or(words)).font(ty.small).color(color).wrap().shrink();
    let words = s
        .motion
        .come(Effect::Note, "agent-words", words.key("agent-words"), [0.0, NOTE]);
    let mut r = row()
        .key("agent-line")
        .min_w(0.0)
        .shrink()
        .gap(space.inline)
        .items_center()
        .children(works.then(|| s.motion.pen("agent-pen", look)))
        .child(words);
    if run.is_some_and(|r| r != call::Run::Stopping) {
        r = r.child(call::stop_button(look));
    }
    if calls {
        r = r.children(call::button(s, "call-agent".into(), look));
        let label = if s.copied { "copied" } else { "copy_request" };
        r = r.child(
            Button::new(look.tr(label))
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut Window, tx: &mut Tx| s.copy_request(tx))
                .build(k)
                .key("copy-request"),
        );
    }
    Some(r)
}

/// The state of the person's choice, beside who chose; `None` when nobody follows it.
pub fn step(s: &Window, b: &Block, dec: &Decision, look: Look) -> Option<El> {
    let d = &s.snap.document;
    let p = s.snap.agent.picks.get(&b.id)?;
    if d.done() || dec.decided_by != Author::Person {
        return None;
    }
    let words = match status::step(p, s.now) {
        Step::Waiting => look.tr("pick_waiting"),
        Step::Seen(note) => with(look.tr("pick_seen"), &note),
        Step::Rewriting(blocks) => look.tf("pick_rewriting", &[("what", &names(d, &blocks, s.media.on))]),
        Step::Complete => look.tr("pick_complete"),
    };
    Some(
        text(words)
            .font(look.page.text.note)
            .color(look.k.c.text_faint)
            .wrap()
            .shrink()
            .key(format!("step-{}", b.id)),
    )
}

/// The key of the words on a block the agent writes anew now, or on one marked `rewrite`: the mark
/// alone says that the block waits for it, not that anybody writes.
pub fn rewrite_key(s: &Window, b: &Block) -> Option<&'static str> {
    if writes(s).contains(&b.id) {
        return Some("rewrite");
    }
    b.rewrite.then_some("rewrite_waits")
}

/// The blocks the agent writes anew now, by its own fresh word.
pub fn writes(s: &Window) -> BTreeSet<String> {
    match s.snap.document.done() {
        true => BTreeSet::new(),
        false => status::rewriting(&s.snap.agent, s.now),
    }
}

/// The note of the agent's work on the line of the window.
pub fn note(s: &Window) -> Option<String> {
    match s.agent_line()? {
        Line::Working { note, .. } if status::at_work(&s.snap.agent, s.now) => Some(note),
        _ => None,
    }
}

/// The request the person gives to the agent.
pub fn request(s: &Window) -> Option<String> {
    let path = s.path()?.display().to_string();
    Some(texts::tf(s.lang(), "agent_request", &[("file", &path)]))
}
