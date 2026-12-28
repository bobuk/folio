//! Ordinary Markdown in the window (SPEC §3.1): its text is not edited here, a list of boxes may
//! become a decision when the person agrees, and what the text does not hold any more stands at
//! the end of the page. The host says what there is ([`crate::Host::text_edits`],
//! [`crate::Host::checklists`], [`crate::Host::lost_choices`]); one with none of it has no such
//! parts.

use folio_core::markdown::{Checklist, LostChoice};
use folio_core::{Block, Thread};
use rune::{El, Key, KeyEvent, Tx, col, row};

use crate::call::small;
use crate::clean_copy::Saving;
use crate::host::Host;
use crate::look::{Look, main_button};
use crate::panels::control;
use crate::pick::{check, row_box};
use crate::say::text;
use crate::win::{Shown, Window};
use crate::{agent, texts, threads};

/// What the host has now, and the list the person was asked about.
pub(crate) struct Ordinary {
    pub text_edits: bool,
    lists: Vec<Checklist>,
    lost: Vec<LostChoice>,
    consent: Option<Consent>,
    /// The host saves clean copies.
    pub copies: bool,
    /// The open panel of a clean copy.
    pub saving: Option<Saving>,
}

/// The question whether a list is a decision. Nothing is written before the person agrees.
struct Consent {
    list: Checklist,
    /// The one the person chose, when several are marked.
    pick: Option<usize>,
    error: Option<String>,
}

impl Consent {
    /// Several options are marked, and the person chose none of them yet.
    fn unclear(&self) -> bool {
        self.list.marked().len() > 1 && self.pick.is_none()
    }
}

impl Ordinary {
    pub fn of(host: &dyn Host) -> Ordinary {
        Ordinary {
            text_edits: host.text_edits(),
            lists: host.checklists(),
            lost: host.lost_choices(),
            consent: None,
            copies: host.clean_copy().is_some(),
            saving: None,
        }
    }
}

impl Window {
    /// Asks the host again. A question about a list that reads another way now goes, with a word.
    pub(crate) fn reload_ordinary(&mut self) {
        let was = std::mem::replace(&mut self.ordinary, Ordinary::of(&*self.host));
        self.ordinary.saving = was.saving;
        let Some(c) = was.consent else { return };
        if self.ordinary.lists.contains(&c.list) {
            self.ordinary.consent = Some(c);
        } else {
            self.error = Some(Shown {
                at: None,
                text: texts::t(self.lang(), "decide_changed").to_owned(),
            });
        }
    }

    fn ask_consent(&mut self, list: Checklist) {
        self.ordinary.consent = Some(Consent {
            list,
            pick: None,
            error: None,
        });
    }

    /// The person agrees: the host makes the decision, or the question stays with the reason.
    fn give_consent(&mut self) {
        let Some(mut c) = self.ordinary.consent.take_if(|c| !c.unclear()) else {
            return;
        };
        let out = self.host.make_decision(&c.list, c.pick);
        self.error = None;
        self.reload();
        if let Err(why) = out {
            c.error = Some(why);
            // The host may have refused because the list changed: then there is nothing to ask.
            self.ordinary.consent = Some(c);
            self.reload_ordinary();
        }
    }
}

/// Under a block: the lists of it that may become decisions.
pub(crate) fn offers(s: &Window, b: &Block, look: Look) -> Vec<El> {
    let mine: Vec<&Checklist> = s.ordinary.lists.iter().filter(|l| l.block == b.id).collect();
    let one = |l: &&Checklist| {
        if let Some(c) = s.ordinary.consent.as_ref().filter(|c| c.list == **l) {
            return consent(c, look);
        }
        let first = || l.options.first().map(|o| o.text.as_str()).unwrap_or_default();
        let words = match mine.len() {
            1 => look.tr("decide"),
            // Several lists in one block: each button names its own.
            _ => {
                let name = if l.lead.trim().is_empty() { first() } else { &l.lead };
                look.tf("decide_one", &[("what", &agent::brief(name))])
            }
        };
        let list = (*l).clone();
        let key = format!("decide-{}-{}", l.block, l.number);
        let b = small(words, key, look, move |s| s.ask_consent(list.clone())).help(look.tr("decide_help"));
        row().child(control(b, look))
    };
    mine.iter().map(one).collect()
}

/// The list as the file has it, and the question.
fn consent(c: &Consent, look: Look) -> El {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    // In line with the words of the rows.
    let inset = look.page.option.padding[0];
    let line = |words: String, key: &str| {
        let words = text(words).font(ty.small).color(k.c.text_base).wrap();
        words.px(inset).key(key)
    };
    let marked = c.list.marked().len();
    let note = match marked {
        0 => "decide_none",
        1 => "decide_marked",
        _ => "decide_many",
    };
    let mut options = col().key("decide-options").w_full().gap(space.tight);
    for (i, o) in c.list.options.iter().enumerate() {
        let words = format!("{} {}", if o.marked { "[x]" } else { "[ ]" }, o.text);
        let on = c.pick == Some(i);
        let mut r = row_box(on, look)
            .on(row().key(format!("decide-option-{i}")).w_full())
            .gap(space.inline)
            .items_center()
            .label(words.clone());
        if marked > 1 {
            r = control(
                r.child(check(on, look))
                    .cursor(rune::Cursor::Pointer)
                    .a11y_selected(on)
                    .on_press(move |s: &mut Window| {
                        if let Some(c) = &mut s.ordinary.consent {
                            c.pick = Some(i);
                        }
                    }),
                look,
            );
        }
        options = options.child(
            r.child(
                text(words)
                    .font(ty.small)
                    .color(k.c.text_base)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            ),
        );
    }
    let agree = main_button(look.tr("decide"), look)
        .disabled(c.unclear())
        .on_press(|s: &mut Window| s.give_consent())
        .build(k);
    let cancel = small(look.tr("cancel"), "decide-cancel".into(), look, |s| {
        s.ordinary.consent = None
    });
    let mut panel = look
        .page
        .decision
        .on(col().key("decide-panel").w_full().gap(space.lines))
        .selection_group(true)
        .on_key(|s: &mut Window, ev: &KeyEvent, _: &mut Tx| {
            let close = ev.key == Key::Escape;
            if close {
                s.ordinary.consent = None;
            }
            close
        })
        .child(
            text(look.tr("decide_title"))
                .font(ty.small_strong)
                .color(k.c.text_strong)
                .wrap()
                .px(inset)
                .pt(space.lines)
                .key("decide-title"),
        )
        .child(options)
        .child(line(look.tr(note), "decide-note"))
        .child(line(look.tr("decide_file"), "decide-file").color(k.c.text_muted));
    if let Some(why) = &c.error {
        let words = look.tf("decide_failed", &[("what", why)]);
        panel = panel.child(line(words, "decide-error").color(look.holds));
    }
    let buttons = row().gap(space.inline).items_center().px(inset).pb(space.lines);
    panel.child(
        buttons
            .child(control(agree, look).key("decide-agree"))
            .child(control(cancel, look)),
    )
}

/// At the end of the page: decisions whose list the text does not hold as it was, and the threads
/// of gone blocks that stand nowhere else.
pub(crate) fn lost(s: &Window, look: Look) -> Option<El> {
    if s.ordinary.text_edits {
        return None;
    }
    let d = &s.snap.document;
    // An open one has a card already, where the threads stand beside their words.
    let alone = |t: &&Thread| d.block(t.block()).is_none() && (t.closed() || !s.beside.on);
    let threads: Vec<El> = d
        .threads
        .iter()
        .filter(alone)
        .map(|t| threads::thread(s, t, look))
        .collect();
    if threads.is_empty() && s.ordinary.lost.is_empty() {
        return None;
    }
    let title = text(look.tr("lost_title"))
        .font(look.page.text.section)
        .color(look.k.c.text_strong)
        .wrap();
    Some(
        col()
            .key("lost")
            .w_full()
            .gap(look.page.space.section)
            .child(title.key("lost-title"))
            .children(s.ordinary.lost.iter().map(|l| choice(l, look)))
            .children(threads),
    )
}

/// A choice with no list: why, the options, and what was chosen.
fn choice(l: &LostChoice, look: Look) -> El {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let question = if l.question.trim().is_empty() {
        look.tr("lost_choice")
    } else {
        l.question.clone()
    };
    let inset = look.page.option.padding[0];
    let why = if l.ambiguous { "lost_ambiguous" } else { "lost_missing" };
    let mut c = look
        .page
        .decision
        .on(col().key(format!("lost-{}", l.block)).w_full().gap(space.lines))
        .child(
            text(question)
                .font(ty.small_strong)
                .color(k.c.text_strong)
                .wrap()
                .px(inset)
                .pt(space.lines),
        )
        .child(
            text(look.tr(why))
                .font(ty.note)
                .color(look.holds)
                .wrap()
                .px(inset)
                .key(format!("lost-why-{}", l.block)),
        );
    let line = |on: bool, words: &str, key: String| {
        let words = text(words).font(ty.small).color(k.c.text_base).wrap();
        row_box(on, look)
            .on(row().key(key).w_full().gap(space.inline).items_center())
            .child(check(on, look))
            .child(words.grow(1.0).min_w(0.0))
    };
    let chosen = l.chosen.filter(|_| l.own.is_none());
    for (i, o) in l.options.iter().enumerate() {
        let on = chosen == Some(i);
        let key = if on { "lost-chosen" } else { "lost-option" };
        c = c.child(line(on, &o.text, format!("{key}-{}-{i}", l.block)));
    }
    if let Some(own) = &l.own {
        c = c.child(line(true, own, format!("lost-own-{}", l.block)));
    }
    c
}
