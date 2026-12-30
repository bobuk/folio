//! What the person typed and did not send (SPEC §7): a question, a reply, an own answer or an
//! edit of a block. The window hands each change to a host that keeps such input
//! ([`crate::Host::keep_unfinished`]) in the frame of the edit, and opens it again where it was.
//! It sends nothing by itself. A host that keeps none has the window as it was.
//!
//! The fields themselves are the window's ([`Composer`], [`crate::Editor`], `replies`); here is
//! the record of each: its place, and what the place said when the field opened.

mod view;

use std::collections::BTreeMap;

use folio_core::{
    Anchor, Block, Content, ContentVersion, MessageKind, PartRange, Resolution, Selected, Thread, ThreadId,
};
use rune::{TextEdit, TextMark, Tx};

use crate::edit::Writes;
use crate::texts;
use crate::win::{Composer, Window};

pub(crate) use view::{drop_button, error, lost, on_block, was};

/// Where unfinished input belongs. Each place keeps one input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A question on the words of an anchor, as they were when the field opened.
    Ask(Anchor),
    /// A question on words of one part of a decision, with the part and the option as they were
    /// seen: an option may have no id yet, and two may have the same words.
    AskPart {
        block: String,
        words: PartRange,
    },
    /// A question on more words than one place says: `first` is the place it holds to, one of the
    /// two above. Other words that hold to the same place are another question. Made by
    /// [`Place::with`].
    AskWide {
        first: Box<Place>,
        selected: Selected,
    },
    Reply(ThreadId),
    /// An own answer to the decision with this block id.
    Own(String),
    /// New words for the text block with this id.
    Edit(String),
}

impl Place {
    /// The place of a question on all of `selected`, which holds to this one. Only a question has
    /// such words in its place; those of a reply may change while it is written.
    pub fn with(self, selected: Option<Selected>) -> Place {
        match (self, selected) {
            (first @ (Place::Ask(_) | Place::AskPart { .. }), Some(selected)) => Place::AskWide {
                first: Box::new(first),
                selected,
            },
            (place, _) => place,
        }
    }

    /// The one place it holds to.
    pub fn first(&self) -> &Place {
        match self {
            Place::AskWide { first, .. } => first.first(),
            place => place,
        }
    }

    /// All the words of the question, when its first place does not say them.
    pub fn selected(&self) -> Option<&Selected> {
        match self {
            Place::AskWide { selected, .. } => Some(selected),
            _ => None,
        }
    }

    /// The block of a question, an own answer or an edit.
    pub(crate) fn block(&self) -> Option<&str> {
        match self.first() {
            Place::Ask(a) => Some(&a.block),
            Place::AskPart { block, .. } | Place::Own(block) | Place::Edit(block) => Some(block),
            Place::Reply(_) | Place::AskWide { .. } => None,
        }
    }

    /// The question's block, its words and, in a decision, the part they are in, as they were
    /// when the field opened.
    fn question(&self) -> Option<(String, Anchor, Option<PartRange>)> {
        match self.first() {
            Place::Ask(a) => Some((a.block.clone(), a.clone(), None)),
            Place::AskPart { block, words } => Some((block.clone(), words.picked(block)?, Some(words.clone()))),
            _ => None,
        }
    }
}

/// One unfinished input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfinished {
    pub place: Place,
    /// Exactly what the field holds; empty when the person took everything out.
    pub text: String,
    /// The version of the place's block when the field opened. An edit or an own answer is saved
    /// on it, so a block that changed since asks for a second save.
    pub base: ContentVersion,
    /// The block's heading, or its id.
    pub name: String,
    /// What the place said then: the block's words, a decision's question and options, or the
    /// thread's quote and messages. It stays readable when the place is gone.
    pub source: String,
    /// The words the field opened with.
    pub start: String,
    /// What a question or a reply is when it is sent: an unsent instruction opens again as one.
    /// An own answer and an edit have no kind, and say `Question`.
    pub kind: MessageKind,
}

/// What the window knows of the unfinished input of its document.
#[derive(Default)]
pub(crate) struct Kept {
    /// The host keeps unfinished input.
    pub on: bool,
    /// Every input, also of the open fields, once the person changed it.
    pub items: Vec<Unfinished>,
    /// The records of the open fields, as they were handed over last.
    pub ask: Option<Unfinished>,
    pub field: Option<Unfinished>,
    replies: BTreeMap<ThreadId, Unfinished>,
    /// The words selected for the kept replies.
    selections: Vec<(Place, Selected)>,
    /// Changes the host did not take; they are tried again.
    unsaved: Vec<Place>,
    undropped: Vec<Place>,
    tried: i64,
    /// Why the host could not keep or read the input.
    pub error: Option<String>,
}

/// What a block says, for a person who reads it later.
fn words_of(b: &Block) -> String {
    match &b.content {
        Content::Text { text } => text.clone(),
        Content::Decision(d) => {
            let options = d.options.iter().map(|o| format!("{}) {}", o.label, o.text));
            std::iter::once(format!("{}\n", d.question))
                .chain(options)
                .collect::<Vec<_>>()
                .join("\n")
        }
    }
}

/// The option or the part that was asked about, as it was seen.
fn words_of_part(w: &PartRange) -> String {
    match &w.option {
        Some(o) => format!("{}) {}", o.label, o.text),
        None => w.seen.clone(),
    }
}

fn words_of_thread(t: &Thread) -> String {
    let quote = (!t.anchor.is_whole_block()).then(|| format!("«{}»", t.anchor.quote));
    let messages = t.messages.iter().map(|m| m.text.clone());
    quote.into_iter().chain(messages).collect::<Vec<_>>().join("\n\n")
}

impl Kept {
    /// The record of an open field, once the person changed it.
    pub fn typed(&self, open: &Option<Unfinished>) -> Option<&Unfinished> {
        open.as_ref().and_then(|r| self.find(&r.place))
    }

    fn selected(&self, place: &Place) -> Option<&Selected> {
        self.selections.iter().find(|(p, _)| p == place).map(|(_, s)| s)
    }

    pub fn find(&self, place: &Place) -> Option<&Unfinished> {
        self.items.iter().find(|i| i.place == *place)
    }
}

impl Window {
    /// The words of the button that closes a field: with a host that keeps the input it only
    /// hides the field.
    pub(crate) fn close_word(&self) -> &'static str {
        if self.kept.on { "hide" } else { "cancel" }
    }

    /// Esc closes a field: always where the host keeps its words, else only one with nothing
    /// typed in it.
    pub(crate) fn may_close(&self, typed: bool) -> bool {
        self.kept.on || !typed
    }

    /// The record of a field that opens now on `place`, with the words `start` in it.
    fn record(&self, place: Place, start: &str) -> Option<Unfinished> {
        let d = &self.snap.document;
        let (b, source) = match place.first() {
            Place::Ask(a) => d.block(&a.block).map(|b| (b, words_of(b)))?,
            Place::AskPart { block, words } => (d.block(block)?, words_of_part(words)),
            Place::Own(id) | Place::Edit(id) => d.block(id).map(|b| (b, words_of(b)))?,
            Place::Reply(t) => {
                let t = d.thread(t)?;
                (d.block(t.block())?, words_of_thread(t))
            }
            Place::AskWide { .. } => return None,
        };
        Some(Unfinished {
            place,
            text: start.to_owned(),
            base: b.content_version(),
            name: b.heading.clone().unwrap_or_else(|| b.id.clone()),
            source,
            start: start.to_owned(),
            kind: MessageKind::Question,
        })
    }

    /// The input kept for `place`, else a new record of it.
    pub(crate) fn kept_or_new(&self, place: Place, start: &str) -> Option<Unfinished> {
        self.kept.find(&place).cloned().or_else(|| self.record(place, start))
    }

    /// The kept question on the same words of the block as it reads now.
    fn kept_ask_at(&self, place: &Place) -> Option<Unfinished> {
        let (block, anchor, _) = place.question()?;
        let b = self.snap.document.block(&block)?;
        let text = b.text();
        let here = |was: &Place| match (was.first(), place.first()) {
            (Place::Ask(a), Place::Ask(_)) => a.block == block && a.resolve(&text) == anchor.resolve(&text),
            (Place::AskPart { block: of, words: was }, Place::AskPart { words, .. }) => {
                *of == block && matches!((was.find(b), words.find(b)), (Ok(x), Ok(y)) if x == y)
            }
            _ => false,
        };
        let same = |i: &&Unfinished| i.place.selected() == place.selected() && here(&i.place);
        self.kept.items.iter().find(same).cloned()
    }

    /// The question of `place` with the words `text` in its field.
    fn composer_at(&self, place: &Place, text: &str, kind: MessageKind) -> Option<Composer> {
        let (block, seen, words) = place.question()?;
        let now = words.as_ref().map(|w| w.find(self.snap.document.block(&block)?).ok());
        let moved = matches!(now, Some(None));
        let anchor = now.flatten().map_or(seen, |(_, a)| a);
        Some(Composer {
            block,
            anchor,
            mark: None,
            rect: None,
            edit: TextEdit::new(text),
            words,
            refused: moved.then(|| texts::t(self.lang(), "part_moved").to_owned()),
            kind,
        })
    }

    /// Opens the question of `place` with what was typed there before.
    pub(crate) fn open_ask(&mut self, place: Place, mark: Option<TextMark>, rect: Option<[f32; 4]>) {
        let kept = self.kept_ask_at(&place).or_else(|| self.record(place.clone(), ""));
        let (text, kind) = kept.as_ref().map(|k| (k.text.as_str(), k.kind)).unwrap_or_default();
        self.composer = self
            .composer_at(&place, text, kind)
            .map(|c| Composer { mark, rect, ..c });
        self.about = place.selected().cloned();
        self.kept.ask = kept.filter(|_| self.kept.on);
    }

    /// The question being written keeps the words it is on: it has text and was not refused.
    pub(crate) fn holds_words(&self) -> bool {
        self.asking() && self.composer.as_ref().is_some_and(|c| c.refused.is_none())
    }

    /// Opens the question of a selection. A refused one goes over to these words with its text;
    /// where another one is kept on them, that one opens and the refused one stays kept.
    pub(crate) fn ask_at(&mut self, place: Place, mark: Option<TextMark>, rect: Option<[f32; 4]>) {
        if self.holds_words() {
            return;
        }
        self.keep_typed();
        let refused = self.composer.take().filter(|c| c.refused.is_some());
        let old = self.kept.ask.take();
        self.open_ask(place, mark, rect);
        let (Some(was), Some(c)) = (refused, &mut self.composer) else {
            return;
        };
        if c.edit.text.is_empty() {
            (c.edit, c.kind) = (was.edit, was.kind);
            // The words are kept at the new place before they go from the old one.
            self.keep_typed();
            if let Some(old) = old.filter(|o| self.kept.ask.as_ref().is_some_and(|n| n.place != o.place)) {
                self.forget(&old.place);
            }
        }
    }

    /// Closes the question; a host that keeps unfinished input has its words.
    pub fn close_ask(&mut self) {
        self.keep_typed();
        self.composer = None;
        self.about = None;
        self.kept.ask = None;
        self.in_ask = false;
    }

    /// Opens a closed input again, where it was: a question under its block, an edit or an own
    /// answer in its field.
    pub(crate) fn resume(&mut self, place: &Place, tx: &mut Tx) {
        match place {
            Place::Ask(_) | Place::AskPart { .. } | Place::AskWide { .. } => {
                self.close_ask();
                let Some(kept) = self.kept.find(place).cloned() else {
                    return;
                };
                self.composer = self.composer_at(place, &kept.text, kept.kind);
                self.about = place.selected().cloned();
                self.kept.ask = Some(kept);
                tx.focus("ask-field", false);
                tx.scroll_into_view("ask-inline");
            }
            Place::Edit(id) => {
                self.open_editor(id, Writes::Text, tx);
            }
            Place::Own(id) => {
                self.open_editor(id, Writes::Own, tx);
            }
            Place::Reply(t) => tx.focus(format!("reply-{t}"), false),
        }
    }

    /// Hands every field the person changed to the host. True when something was handed over:
    /// the view shows it.
    pub(crate) fn keep_typed(&mut self) -> bool {
        if self.composer.is_none() {
            self.about = None;
        }
        if !self.kept.on {
            return false;
        }
        // A host's part may have closed a field by itself.
        self.kept.ask.take_if(|_| self.composer.is_none());
        self.kept.field.take_if(|_| self.editor.is_none());
        let mut changed = Vec::new();
        let items = &self.kept.items;
        let mut take = |rec: &mut Unfinished, text: &str, kind: MessageKind| {
            // The kind of an empty field nobody typed in is not worth a record.
            let known = !text.is_empty() || items.iter().any(|i| i.place == rec.place);
            if rec.text != text || (rec.kind != kind && known) {
                rec.text = text.to_owned();
                rec.kind = kind;
                changed.push(rec.clone());
            }
        };
        if let (Some(c), Some(rec)) = (&self.composer, &mut self.kept.ask) {
            take(rec, &c.edit.text, c.kind);
        }
        if let (Some(e), Some(rec)) = (&self.editor, &mut self.kept.field) {
            take(rec, &e.edit.text, MessageKind::Question);
        }
        let new: Vec<Unfinished> = self
            .replies
            .iter()
            .filter(|(t, e)| !e.text.is_empty() && !self.kept.replies.contains_key(t))
            .filter_map(|(t, _)| self.record(Place::Reply(t.clone()), ""))
            .collect();
        for rec in new {
            if let Place::Reply(t) = &rec.place {
                self.kept.replies.insert(t.clone(), rec);
            }
        }
        for (t, rec) in &mut self.kept.replies {
            if let Some(e) = self.replies.get(t) {
                let kind = self.reply_kinds.get(t).copied().unwrap_or_default();
                take(rec, &e.text, kind);
            }
        }
        let any = !changed.is_empty();
        for rec in changed {
            self.keep(rec);
        }
        any | self.keep_selections()
    }

    /// Some words of the person are in this window alone: the host keeps none, or could not take
    /// these, after [`Window::keep_typed`].
    pub(crate) fn loses_words(&self) -> bool {
        let k = &self.kept;
        if !k.on {
            return self.unsent();
        }
        let open = |rec: &Option<Unfinished>| rec.as_ref().is_some_and(|r| k.find(&r.place).is_some());
        let asked = self.asking() && !open(&k.ask);
        let edited = self.editor.as_ref().is_some_and(|e| e.edit.text != e.start) && !open(&k.field);
        let mut replies = self.replies.iter().filter(|(_, e)| !e.text.trim().is_empty());
        let mut about = k.replies.iter().map(|(t, r)| (&r.place, self.reply_about.get(t)));
        !k.unsaved.is_empty()
            || asked
            || edited
            || replies.any(|(t, _)| !k.replies.contains_key(t))
            || about.any(|(p, now)| k.find(p).is_some() && k.selected(p) != now)
    }

    /// Hands over the words selected for the replies, where they are other ones now.
    fn keep_selections(&mut self) -> bool {
        let k = &self.kept;
        let replies = k.replies.iter().map(|(t, r)| (&r.place, self.reply_about.get(t)));
        let new: Vec<(Place, Option<Selected>)> = replies
            .filter(|(p, now)| k.find(p).is_some() && k.selected(p) != *now)
            .map(|(p, now)| (p.clone(), now.cloned()))
            .collect();
        for (place, now) in &new {
            if let Err(e) = self.host.keep_selection(place, now.as_ref()) {
                self.kept.error = Some(e);
                continue;
            }
            self.kept.selections.retain(|(p, _)| p != place);
            self.kept.selections.extend(now.clone().map(|s| (place.clone(), s)));
        }
        !new.is_empty()
    }

    fn keep(&mut self, rec: Unfinished) {
        let place = rec.place.clone();
        let out = self.host.keep_unfinished(&rec);
        let k = &mut self.kept;
        match k.items.iter_mut().find(|i| i.place == place) {
            Some(i) => *i = rec,
            None => k.items.push(rec),
        }
        k.undropped.retain(|p| *p != place);
        k.unsaved.retain(|p| *p != place);
        self.said(out, place, |k| &mut k.unsaved);
    }

    /// The host's answer about `place`: a failure is remembered in `list` and shown.
    fn said(&mut self, out: Result<(), String>, place: Place, list: fn(&mut Kept) -> &mut Vec<Place>) {
        self.kept.tried = self.now;
        match out {
            Ok(()) if self.kept.unsaved.is_empty() && self.kept.undropped.is_empty() => self.kept.error = None,
            Ok(()) => {}
            Err(e) => {
                list(&mut self.kept).push(place);
                self.kept.error = Some(e);
            }
        }
    }

    /// Tries again what the host did not take, once a tick of the clock. True when it tried.
    pub(crate) fn keep_again(&mut self, tx: &mut Tx) -> bool {
        if self.kept.unsaved.is_empty() && self.kept.undropped.is_empty() {
            return false;
        }
        tx.wake_after(std::time::Duration::from_secs(5));
        if self.kept.tried == self.now {
            return false;
        }
        self.keep_now();
        true
    }

    /// Hands over at once what the host did not take before.
    pub(crate) fn keep_now(&mut self) {
        for place in std::mem::take(&mut self.kept.unsaved) {
            if let Some(rec) = self.kept.find(&place).cloned() {
                self.keep(rec);
            }
        }
        for place in std::mem::take(&mut self.kept.undropped) {
            self.forget(&place);
        }
    }

    /// Takes the record of `place` away, here and at the host: it was sent, or the person
    /// dropped it. Other places stay.
    pub(crate) fn forget(&mut self, place: &Place) {
        if !self.kept.on {
            return;
        }
        self.kept.items.retain(|i| i.place != *place);
        self.kept.unsaved.retain(|p| p != place);
        self.kept.undropped.retain(|p| p != place);
        self.kept.selections.retain(|(p, _)| p != place);
        if let Place::Reply(t) = place {
            self.kept.replies.remove(t);
        }
        let out = self.host.discard_unfinished(place);
        self.said(out, place.clone(), |k| &mut k.undropped);
    }

    /// The person dropped what they typed at `place`: its field closes too.
    pub(crate) fn drop_typed(&mut self, place: &Place) {
        if self.kept.ask.as_ref().is_some_and(|r| r.place == *place) {
            self.composer = None;
            self.about = None;
            self.kept.ask = None;
        }
        if self.kept.field.as_ref().is_some_and(|r| r.place == *place) {
            self.editor = None;
            self.kept.field = None;
        }
        if let Place::Reply(t) = place {
            self.replies.remove(t);
            self.reply_kinds.remove(t);
            self.reply_about.remove(t);
        }
        self.forget(place);
    }

    /// Reads the host's records again. What the host did not take yet stays as the window has
    /// it; an open field is never touched. A reply goes into its field, which is always there.
    pub(crate) fn read_kept(&mut self) {
        let Some(read) = self.host.unfinished() else { return };
        let k = &mut self.kept;
        k.on = true;
        let mut items = match read {
            Ok(items) => items,
            Err(e) => {
                k.error = Some(e);
                return;
            }
        };
        if k.unsaved.is_empty() && k.undropped.is_empty() {
            k.error = None;
        }
        items.retain(|i| !k.undropped.contains(&i.place) && !k.unsaved.contains(&i.place));
        items.extend(k.items.iter().filter(|i| k.unsaved.contains(&i.place)).cloned());
        k.items = items;
        k.selections = self.host.unfinished_selections();
        for i in &k.items {
            if let Place::Reply(t) = &i.place
                && self.replies.get(t).is_none_or(|e| e.text.is_empty())
                && !k.replies.contains_key(t)
            {
                self.replies.insert(t.clone(), TextEdit::new(&i.text));
                if i.kind == MessageKind::Instruction {
                    self.reply_kinds.insert(t.clone(), i.kind);
                }
                k.replies.insert(t.clone(), i.clone());
                if let Some((_, words)) = k.selections.iter().find(|(p, _)| *p == i.place) {
                    self.reply_about.insert(t.clone(), words.clone());
                }
            }
        }
    }

    /// The place is in the document, and its field can open there.
    pub(crate) fn has_place(&self, place: &Place) -> bool {
        let d = &self.snap.document;
        let decision = |id: &str| d.block(id).map(|b| b.content.decision().is_some());
        match place.first() {
            Place::Ask(a) => decision(&a.block).is_some(),
            Place::AskPart { block, .. } => decision(block) == Some(true),
            Place::Edit(id) => decision(id) == Some(false),
            Place::Own(id) => decision(id) == Some(true),
            Place::Reply(t) => d.thread(t).is_some_and(|t| !t.closed() && d.block(t.block()).is_some()),
            Place::AskWide { .. } => false,
        }
    }

    /// A question's record no longer fits its block: the words are gone or stand in several
    /// places, or the question is on a whole block that says something else now.
    pub(crate) fn moved_on(&self, rec: &Unfinished) -> bool {
        let block = |id: &str| self.snap.document.block(id);
        match rec.place.first() {
            Place::Ask(a) => block(&a.block).is_some_and(|b| match a.resolve(&b.text()) {
                Resolution::Resolved { .. } => false,
                Resolution::WholeBlock => b.content_version() != rec.base,
                _ => true,
            }),
            Place::AskPart { block: id, words } => block(id).is_some_and(|b| words.find(b).is_err()),
            _ => false,
        }
    }
}
