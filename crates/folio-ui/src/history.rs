//! The versions of a block (SPEC §7), for a host that keeps them ([`crate::Host::history`]): a
//! list under the block, the newest first, and the chosen version compared with the words of now.
//! Looking changes nothing. «Restore this version» does what the comparison shows, or nothing:
//! when the block changed meanwhile the person gets the new comparison and presses again.

use folio_core::{
    BlockHistory, Cause, Error, MessageKind, Passage, Preview, Reason, Revert, Stopped, SuggestionStatus, Version,
    Writer,
};
use rune::{Cursor, El, ScrollSpec, Tx, col, row};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::changes::compare::Comparison;
use crate::changes::{label, parts, reason};
use crate::look::Look;
use crate::panels::control;
use crate::places::Target;
use crate::say::text;
use crate::win::Window;
use crate::{agent, undo};

/// The list of versions scrolls from this height on.
const LIST: f32 = 260.0;

/// The open history: of one block at a time.
pub(crate) struct Open {
    pub block: String,
    list: BlockHistory,
    chosen: Option<Chosen>,
}

/// The version the person looks at.
struct Chosen {
    version: u64,
    comparison: Comparison,
    /// What a restore would do; else why there is none, or nothing for the same words.
    result: Result<Preview, Option<String>>,
    /// The block changed since the person saw the comparison before this one.
    moved: bool,
}

/// A refusal in the person's words, where the window has some.
pub(crate) fn why(e: &Error, look: impl Fn(&str) -> String) -> String {
    match e.rule() {
        "done" => look("reverted_done"),
        "restore.gone" => look("reverted_gone"),
        "undo.over" => look("undo_over"),
        "undo.wording" => look("undo_wording"),
        _ => e.to_string(),
    }
}

impl Window {
    /// Opens the history of `block`, or closes it.
    pub(crate) fn toggle_history(&mut self, block: &str) {
        let open = self.history.take().is_some_and(|h| h.block == block);
        if self.can_go_back && !open {
            self.history = Some(Open {
                block: block.to_owned(),
                list: self.host.block_history(block),
                chosen: None,
            });
        }
    }

    /// The person looks at version `id`; the same one again closes its comparison.
    pub(crate) fn choose_version(&mut self, id: u64) {
        let Some(h) = &self.history else { return };
        let same = h.chosen.as_ref().is_some_and(|c| c.version == id);
        let chosen = if same { None } else { self.compare_version(id) };
        if let Some(h) = &mut self.history {
            h.chosen = chosen;
        }
    }

    fn compare_version(&self, id: u64) -> Option<Chosen> {
        let h = self.history.as_ref()?;
        let words = h.list.versions.iter().find(|v| v.id == id)?.words.as_ref()?;
        let now = Passage::of(self.snap.document.block(&h.block)?);
        let r = Revert::Restore {
            block: h.block.clone(),
            version: id,
        };
        let result = match self.host.preview(&r) {
            Ok(p) => Ok(p),
            Err(_) if now.reads_as(words) => Err(None),
            Err(Stopped::Refused(e)) => Err(Some(why(&e, |key| self.say_in(key)))),
            // A restore asks nothing twice before it is confirmed.
            Err(_) => Err(None),
        };
        let turn = result.iter().flat_map(|p| &p.blocks).find(|t| t.block == h.block);
        let (now, then) = turn.map_or((&now, words), |t| (&t.now, &t.then));
        Some(Chosen {
            version: id,
            comparison: Comparison::of(Some(now), Some(then)),
            result,
            moved: false,
        })
    }

    /// After a change of the document: the list anew, and the comparison with the words of now.
    pub(crate) fn reload_history(&mut self) {
        let Some(h) = &mut self.history else { return };
        if self.snap.document.block(&h.block).is_none() {
            self.history = None;
            return;
        }
        h.list = self.host.block_history(&h.block);
        let Some(old) = h.chosen.take() else { return };
        let mut new = self.compare_version(old.version);
        if let Some(new) = &mut new {
            new.moved = old.moved || new.comparison != old.comparison || new.result != old.result;
        }
        if let Some(h) = &mut self.history {
            h.chosen = new;
        }
    }

    /// Puts back the version the person looks at.
    pub(crate) fn restore_version(&mut self) {
        self.finish_pick(None);
        let Some((h, c)) = self.history.as_ref().and_then(|h| Some((h, h.chosen.as_ref()?))) else {
            return;
        };
        let Ok(seen) = &c.result else { return };
        let r = Revert::Restore {
            block: h.block.clone(),
            version: c.version,
        };
        let out = self.host.revert(&r, seen);
        let failed = match out {
            Ok(done) => {
                self.did(done);
                if let Some(h) = &mut self.history {
                    h.chosen = None;
                }
                None
            }
            Err(Stopped::Refused(e)) => Some(why(&e, |key| self.say_in(key))),
            Err(_) => None,
        };
        // What moved is seen here: the comparison is another one now.
        self.reload();
        if let (Some(why), Some(c)) = (failed, self.history.as_mut().and_then(|h| h.chosen.as_mut())) {
            c.result = Err(Some(why));
        }
    }

    pub(crate) fn say_in(&self, key: &str) -> String {
        crate::texts::t(self.lang(), key).to_owned()
    }

    /// `at` on the person's clock.
    fn when(&self, at: i64) -> String {
        stamp(at + i64::from(self.host.utc_offset(at)))
    }
}

/// `2026-03-14 09:05` of seconds since the epoch.
fn stamp(at: i64) -> String {
    let (days, rest) = (at.div_euclid(86_400), at.rem_euclid(86_400));
    // The civil calendar from days: years start in March, so a leap day is the last one.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day = z.rem_euclid(146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let m = (5 * of_year + 2) / 153;
    let d = of_year - (153 * m + 2) / 5 + 1;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{d:02} {:02}:{:02}", rest / 3600, rest % 3600 / 60)
}

/// «История» of a block, beside «Спросить».
pub(crate) fn button(s: &Window, block: &str, look: Look) -> Option<El> {
    if !s.can_go_back {
        return None;
    }
    let id = block.to_owned();
    let open = s.history.as_ref().is_some_and(|h| h.block == block);
    let b = Button::new(look.tr("history"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .help(look.tr("history_help"))
        .on_press(move |s: &mut Window| s.toggle_history(&id))
        .build(look.k)
        .expanded(open);
    Some(control(b, look).key(format!("history-{block}")))
}

/// The open history under its block.
pub(crate) fn panel(s: &Window, block: &str, look: Look) -> Option<El> {
    let h = s.history.as_ref().filter(|h| h.block == block)?;
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let id = block.to_owned();
    let close = Button::new(look.tr("history_close"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(move |s: &mut Window| s.toggle_history(&id))
        .build(k);
    let title = text(look.tr("history_title"))
        .font(ty.note_strong)
        .color(k.c.text_strong)
        .grow(1.0);
    let head = row()
        .w_full()
        .gap(space.apart)
        .items_center()
        .child(title)
        .child(control(close, look).key("history-close"));
    let note = |words: String, key: &str| text(words).font(ty.note).color(look.holds).wrap().key(key);
    let mut c = look
        .page
        .suggestion
        .on(col().key("history-panel").w_full().gap(space.block))
        .selection_group(true)
        .child(head);
    if let Some(what) = &h.list.unsaved {
        c = c.child(note(look.tf("history_unsaved", &[("what", what)]), "history-trouble"));
    }
    if h.list.damaged > 0 {
        let n = h.list.damaged.to_string();
        c = c.child(note(look.tf("history_damaged", &[("n", &n)]), "history-damaged"));
    }
    if h.list.versions.is_empty() {
        let none = text(look.tr("history_none")).font(ty.note).color(k.c.text_muted);
        c = c.child(none.wrap().key("history-none"));
    } else {
        let rows = h.list.versions.iter().map(|v| version(s, h, v, look));
        c = c.child(
            col()
                .key("history-list")
                .w_full()
                .gap(space.tight)
                .max_h(LIST)
                .scroll(ScrollSpec::default())
                .children(rows),
        );
    }
    if h.list.dropped {
        c = c.child(note(look.tr("history_dropped"), "history-dropped"));
    }
    Some(c.children(h.chosen.as_ref().map(|v| chosen(s, block, v, look))))
}

fn cause(s: &Window, h: &Open, c: &Cause, look: Look) -> String {
    match c {
        Cause::First => look.tr("cause_first"),
        Cause::Written => look.tr("cause_written"),
        Cause::Edited => look.tr("cause_edited"),
        Cause::Picked => look.tr("cause_picked"),
        Cause::Accepted { .. } => look.tr("cause_accepted"),
        Cause::Restored { version } => match h.list.versions.iter().find(|v| v.id == *version) {
            Some(v) => look.tf("cause_restored", &[("when", &s.when(v.at))]),
            None => look.tr("cause_restored_old"),
        },
        Cause::Undone { action, .. } => look.tf("cause_undone", &[("what", &undo::action_words(*action, look))]),
        Cause::Replaced => look.tr("cause_replaced"),
        Cause::Late => look.tr("cause_late"),
        Cause::Found => look.tr("cause_found"),
    }
}

/// One version: when, who and why. A press compares it with the words of now.
fn version(s: &Window, h: &Open, v: &Version, look: Look) -> El {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let who = look.tr(match v.by {
        Writer::Person => "history_you",
        Writer::Agent => "history_agent",
        Writer::Daemon => "history_daemon",
        Writer::Unknown => "history_unknown",
    });
    let mut first = format!("{} · {who}", s.when(v.at));
    let newest = h.list.versions.first().is_some_and(|n| n.id == v.id);
    let now = s.snap.document.block(&h.block).map(Passage::of);
    if newest && now.zip(v.words.as_ref()).is_some_and(|(a, b)| a.reads_as(b)) {
        first = format!("{first} · {}", look.tr("version_current"));
    }
    let id = v.id;
    let on = h.chosen.as_ref().is_some_and(|c| c.version == id);
    let why = cause(s, h, &v.cause, look);
    let mut line = col()
        .w_full()
        .px(space.inline)
        .py(space.lines)
        .radius(4.0)
        .label(format!("{first}. {why}"))
        .child(text(first).font(ty.small_strong).color(k.c.text_strong).wrap())
        .child(text(why).font(ty.small).color(k.c.text_base).wrap());
    if on {
        line = line.fill(look.accent.alpha(0.12));
    }
    line = if v.words.is_some() {
        let line = line.cursor(Cursor::Pointer).expanded(on);
        control(line.on_press(move |s: &mut Window| s.choose_version(id)), look)
    } else {
        let lost = text(look.tr("version_lost")).font(ty.note).color(look.holds).wrap();
        // Only words, and not disabled: a disabled row has no menu for the selected ones.
        line.child(lost.key(format!("version-lost-{id}")))
    };
    let mut c = col().w_full().gap(space.tight).child(line.key(format!("version-{id}")));
    if let Cause::Accepted { thread, .. } = &v.cause {
        let there = s.snap.document.thread(thread);
        let first = there.and_then(|t| t.messages.first());
        if let Some(m) = first {
            let to = Target::Thread(thread.clone());
            let key = match m.kind {
                Some(MessageKind::Instruction) => "why_instruction",
                _ => "why_thread",
            };
            let words = look.tf(key, &[("what", m.text.trim())]);
            let line = link(words, to, look).key(format!("version-thread-{id}"));
            c = c.child(col().w_full().px(space.inline).child(line));
        }
    }
    // In line with the words above, which stand inside their row.
    let why = |(n, r): (usize, &Reason)| {
        let line = reason(s, r, format!("version-why-{n}-{id}"), look);
        col().w_full().px(space.inline).child(line)
    };
    c.children(v.reasons.iter().enumerate().map(why))
}

/// Words that lead to a place of the document.
fn link(words: String, to: Target, look: Look) -> El {
    let line = text(words)
        .font(look.page.text.small)
        .color(look.accent)
        .wrap()
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Window, tx: &mut Tx| s.go(to.clone(), tx));
    control(line, look)
}

/// The chosen version beside the words of now, and what else a restore does.
fn chosen(s: &Window, block: &str, c: &Chosen, look: Look) -> El {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let line = |words: String, key: &str| text(words).font(ty.note).color(k.c.text_muted).wrap().key(key);
    let mut out = col().key("version-view").w_full().gap(space.block);
    if c.moved {
        out = out.child(line(look.tr("version_moved"), "version-moved").color(look.holds));
    }
    if !c.comparison.changed() {
        return out.child(line(look.tr("version_same"), "version-same"));
    }
    out = out
        .child(line(look.tr("version_compare"), "version-legend"))
        .children(parts(&c.comparison, &format!("version-{block}"), look));
    match &c.result {
        Ok(p) => {
            let go = Button::new(look.tr("version_restore"))
                .control_size(ControlSize::Small)
                .on_press(|s: &mut Window| s.restore_version())
                .build(k);
            out.children(effects(s, p, look))
                .child(row().child(control(go, look).key("version-restore")))
        }
        Err(Some(why)) => out.child(line(look.tf("version_cannot", &[("what", why)]), "version-cannot")),
        Err(None) => out,
    }
}

/// What a restore or an undo does beside the words.
pub(crate) fn effects(s: &Window, p: &Preview, look: Look) -> Vec<El> {
    let names = |all: &[String]| {
        let all = all.iter().map(|b| agent::name(&s.snap.document, b, s.media.on));
        all.collect::<Vec<_>>().join(", ")
    };
    let status = |want| p.suggestions.iter().any(|(_, st)| *st == want);
    let lost = p.homeless.len().to_string();
    let all = [
        (p.thread.is_some(), "will_reopen", String::new()),
        (status(SuggestionStatus::Proposed), "will_propose", String::new()),
        (status(SuggestionStatus::Stale), "will_expire", String::new()),
        (p.unconfirmed, "will_unconfirm", String::new()),
        (!p.rewrite.is_empty(), "will_rewrite", names(&p.rewrite)),
        (!p.settled.is_empty(), "will_settle", names(&p.settled)),
        (!p.homeless.is_empty(), "will_lose_place", lost),
    ];
    let line = |(_, key, what): (bool, &str, String)| {
        text(look.tf(key, &[("what", &what), ("n", &what)]))
            .font(look.page.text.small)
            .color(look.k.c.text_base)
            .wrap()
            .key(key.replace('_', "-"))
    };
    all.into_iter().filter(|(on, ..)| *on).map(line).collect()
}

/// A title inside a panel.
pub(crate) fn title(key: &str, look: Look) -> El {
    label(key, look)
}

#[cfg(test)]
mod tests {
    use super::stamp;

    #[test]
    fn a_time_reads_as_its_day_and_minute() {
        assert_eq!(stamp(0), "1970-01-01 00:00");
        assert_eq!(stamp(951_782_399), "2000-02-28 23:59");
        assert_eq!(stamp(951_782_400), "2000-02-29 00:00");
        assert_eq!(stamp(1_772_323_200), "2026-03-01 00:00");
        assert_eq!(stamp(-60), "1969-12-31 23:59");
    }
}
