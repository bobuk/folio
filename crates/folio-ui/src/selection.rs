//! What stands at the selected words (SPEC §7): «Прокомментировать» and «Копировать» under them, the
//! same two on the right button, and the comment that opens with the first typed letter. The bar
//! takes neither the selection nor the keyboard: the person may only want to copy.

use folio_core::Selected;
use rune::{
    Align, El, ElementInfo, Key, KeyEvent, PopupItem, PopupMenu, SelectionChange, SelectionMenuContext, Side, TextEdit,
    TextMark, TextSelection, Tx, col, row,
};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::composer::close_untouched;
use crate::look::{Look, main_button};
use crate::quotation::{About, about, beside_field};
use crate::win::Window;
use crate::{icons, panels, reattach, texts};

/// The id of the comment in a menu. The one of a copy is Rune's own.
const COMMENT: &str = "comment";
const COPY: &str = "copy";

/// The words selected now.
#[derive(Clone, Debug)]
pub(crate) struct Selection {
    /// What a comment on them is about; `None`: they are only copied.
    about: Option<About>,
    /// They stay painted while the comment is written.
    mark: Option<TextMark>,
    /// As ⌘C takes them.
    text: String,
    /// Where the first of them is drawn.
    path: String,
}

impl Selection {
    fn of(s: &Window, sel: &TextSelection, els: &[ElementInfo]) -> Selection {
        Selection {
            about: about(s, sel, els),
            mark: first_mark(sel),
            text: sel.text().to_owned(),
            path: sel.texts().first().map(|t| t.path().to_owned()).unwrap_or_default(),
        }
    }

    fn is(&self, sel: &TextSelection) -> bool {
        self.text == sel.text() && self.mark == first_mark(sel)
    }
}

/// The first of the selected words, where they are.
fn first_mark(sel: &TextSelection) -> Option<TextMark> {
    sel.texts().iter().find(|t| t.is_selected()).map(|t| t.mark())
}

impl Window {
    /// The selected words are on the screen and not under `key`: what is there may change, and it
    /// is not what the page holds its place by.
    pub(crate) fn elsewhere(&self, key: &str) -> bool {
        let here = |p: &Selection| p.path.split('/').any(|part| part == key);
        self.selection_in_sight.get() && self.selection.as_ref().is_some_and(|p| !here(p))
    }

    /// Where the selected words are drawn, when they are on the screen.
    pub(crate) fn selected_path(&self) -> Option<&str> {
        let p = self.selection.as_ref().filter(|_| self.selection_in_sight.get())?;
        Some(&p.path).filter(|p| !p.is_empty()).map(String::as_str)
    }
}

/// `el`, keyed `key`, does not hold the page in place while the selected words elsewhere do.
pub(crate) fn steady(s: &Window, el: El, key: &str) -> El {
    if s.elsewhere(key) { el.no_scroll_anchor() } else { el }
}

/// The selection changed: when it is finished, its bar comes. The comment being written keeps its
/// place and its words; one nobody typed in closes.
pub(crate) fn changed(s: &mut Window, c: &SelectionChange, tx: &mut Tx) {
    if let Some(sel) = c.selection() {
        s.forget_pick(sel);
    }
    if c.dragging() {
        s.dragged = true;
        return;
    }
    s.hint = None;
    s.selection = None;
    if s.beside.moving.is_some() {
        return c.selection().into_iter().for_each(|sel| reattach::take(sel, tx));
    }
    let Some(sel) = c.selection() else {
        // A press elsewhere; one into the question itself takes the selection too.
        if !s.in_ask {
            close_untouched(s);
        }
        return;
    };
    let sel = sel.clone();
    // The whole of the drawn texts says where in them the words are.
    tx.read_elements(move |s: &mut Window, els, _| {
        let now = Selection::of(s, &sel, els);
        // The word a double click selects, when the click opened the block's editor.
        let edited = |b: &str| s.editor.as_ref().is_some_and(|e| e.block == b);
        let of_edited = matches!(&now.about, Some(About::Text(at)) if at.block().is_some_and(edited));
        if of_edited && !beside_field(&now.path) {
            return;
        }
        close_untouched(s);
        s.selection = Some(now);
        // A refused question waits for other words: it goes over to these, its card is their bar.
        if s.composer.as_ref().is_some_and(|c| c.refused.is_some())
            && let Some(About::Text(place)) = s.selection.as_ref().and_then(|p| p.about.clone())
        {
            let mark = s.selection.take().and_then(|p| p.mark);
            s.ask_at(place, mark, s.last_rect.get());
            s.keep_typed();
        }
    });
}

impl Window {
    /// The selected words are of the text, not of a thread.
    fn selected_text(&self) -> bool {
        let about = self.selection.as_ref().and_then(|p| p.about.as_ref());
        matches!(about, Some(About::Text(..)))
    }

    /// A comment on the selected words can be written now.
    fn commentable(&self) -> bool {
        self.can_comment(self.selection.as_ref().and_then(|p| p.about.as_ref()))
    }

    /// A comment on words that are `about` this can be written now. A question with typed words
    /// gives its place only where the host keeps them; while a thread looks for its new words, the
    /// selection is for it.
    fn can_comment(&self, about: Option<&About>) -> bool {
        match about.filter(|_| self.beside.moving.is_none()) {
            Some(About::Text(..)) => !self.holds_words() || self.kept.on,
            Some(About::Thread(..)) => true,
            None => false,
        }
    }

    /// Opens the comment on the selected words with `typed` in its field: a question at them, or
    /// the reply of their thread. True when there are such words.
    pub(crate) fn comment(&mut self, typed: &str, tx: &mut Tx) -> bool {
        if !self.commentable() {
            return false;
        }
        let Some(Selection { about, mark, .. }) = self.selection.take() else {
            return false;
        };
        let add = |e: &TextEdit| TextEdit::new(format!("{}{typed}", e.text));
        match about {
            Some(About::Text(place)) => {
                if self.holds_words() {
                    self.close_ask();
                }
                self.ask_at(place, mark, self.last_rect.get());
                if let Some(c) = self.composer.as_mut().filter(|_| !typed.is_empty()) {
                    c.edit = add(&c.edit);
                }
                self.in_ask = true;
                tx.focus("ask-field", tx.by_keys());
            }
            Some(About::Thread(thread, words)) => {
                close_untouched(self);
                self.reply_about.insert(thread.clone(), words);
                let e = self.field(Some(&thread));
                if !typed.is_empty() {
                    *e = add(e);
                }
                let key = format!("reply-{thread}");
                tx.focus(key.clone(), tx.by_keys());
                tx.scroll_into_view(key);
            }
            None => return false,
        }
        self.keep_typed();
        true
    }

    fn copy_selection(&mut self, tx: &mut Tx) {
        let now = tx.text_selection().map(|t| t.text().to_owned());
        if let Some(words) = now.or_else(|| self.selection.as_ref().map(|p| p.text.clone())) {
            tx.copy(words);
        }
    }

    /// The words selected for the reply being written in `thread`.
    pub(crate) fn drop_reply_words(&mut self, thread: &folio_core::ThreadId) {
        self.reply_about.remove(thread);
        self.keep_typed();
    }
}

/// With words selected and no field open: a letter or Tab opens their comment, ⌘⇧I opens it as an
/// instruction, Esc takes the selection back.
pub(crate) fn on_key(s: &mut Window, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.focused().is_some() || s.selection.is_none() {
        return false;
    }
    match &ev.key {
        // A space scrolls the page.
        Key::Text(t) if !t.trim().is_empty() && !ev.mods.cmd && !ev.mods.ctrl => {
            let t = t.clone();
            s.comment(&t, tx)
        }
        Key::Tab if !ev.mods.shift => s.comment("", tx),
        Key::Escape => {
            s.selection = None;
            tx.clear_text_selection();
            true
        }
        _ if crate::instructions::is_shortcut(ev) && s.instructions() && s.selected_text() => {
            s.comment("", tx) && s.toggle_field(None)
        }
        _ => false,
    }
}

/// The bar under the selected words.
pub(crate) fn bar(s: &Window, look: Look) -> Option<El> {
    s.selection.as_ref()?;
    let at = s.last_rect.get()?;
    let k = look.k;
    let mut bar = row()
        .key("selection-bar")
        .gap(4.0)
        .padding(4.0)
        .items_center()
        .radius(10.0)
        .fill(k.c.surface_raised_base)
        .border(1.0, k.c.border_weak)
        .keeps_text_selection();
    if s.commentable() {
        bar = bar.child(
            main_button(look.tr("comment"), look)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut Window, tx: &mut Tx| {
                    s.comment("", tx);
                })
                .build(k)
                .key("selection-comment")
                .keeps_text_selection(),
        );
    }
    bar = bar.child(
        Button::new(look.tr("copy"))
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .on_press(|s: &mut Window, tx: &mut Tx| s.copy_selection(tx))
            .build(k)
            .key("selection-copy")
            .keeps_text_selection(),
    );
    Some(bar.anchored_rect(at, Side::Bottom, Align::Start, 6.0))
}

/// The menu of the right button on selected words: the same two.
pub(crate) fn menu(s: &Window, c: &SelectionMenuContext, menu: PopupMenu) -> PopupMenu {
    if c.link_url().is_some() {
        return menu;
    }
    let Some(sel) = c.selection() else {
        return PopupMenu::new();
    };
    // On macOS the right button has selected its word just now, and [`changed`] comes after this.
    entries(s, s.can_comment(about(s, sel, &[]).as_ref()))
}

fn entries(s: &Window, comment: bool) -> PopupMenu {
    let title = |key| texts::t(s.lang(), key);
    let mut out = PopupMenu::new();
    if comment {
        out = out.item(PopupItem::new(COMMENT, title("comment")));
    }
    out.item(PopupItem::new(COPY, title("copy")))
}

/// The person took `id` of [`menu`], which was about the words of `c`.
pub(crate) fn picked_on(s: &mut Window, id: &str, c: &SelectionMenuContext, tx: &mut Tx) {
    match c.selection() {
        Some(sel) if id == COMMENT && !s.selection.as_ref().is_some_and(|p| p.is(sel)) => {
            let sel = sel.clone();
            tx.read_elements(move |s: &mut Window, els, tx| {
                s.selection = Some(Selection::of(s, &sel, els));
                s.comment("", tx);
            });
        }
        _ => picked(s, id, tx),
    }
}

pub(crate) fn picked(s: &mut Window, id: &str, tx: &mut Tx) {
    match id {
        COMMENT => {
            s.comment("", tx);
        }
        COPY => s.copy_selection(tx),
        _ => {}
    }
}

/// The menu of a link: Open and Copy, for a place in a file its path. On selected words their own
/// two come first.
pub(crate) fn link_menu(s: &Window, link: &crate::links::Link) -> PopupMenu {
    let title = |key| texts::t(s.lang(), key);
    let copy = match link {
        crate::links::Link::File(_) => "copy_path",
        crate::links::Link::Url(url) if crate::links::code_place(url).is_some() => "copy_path",
        crate::links::Link::Url(_) => "copy_link",
    };
    let menu = match &s.selection {
        Some(_) => entries(s, s.commentable()).separator(),
        None => PopupMenu::new(),
    };
    menu.item(PopupItem::new("link-open", title("open_link")))
        .item(PopupItem::new("link-copy", title(copy)))
}

/// The words a message quotes, as a line above it or above the field it is written in: all of
/// them, with the blocks they are in when there are several.
pub(crate) fn quoted(s: &Window, words: &Selected, key: String, look: Look) -> El {
    let mut c = col().key(key).w_full().gap(look.page.space.tight).child(
        crate::say::text(format!("«{}»", words.text))
            .font(look.page.text.note)
            .color(look.k.c.text_muted)
            .wrap(),
    );
    if words.blocks.len() > 1 {
        let d = &s.snap.document;
        let names: Vec<String> = words.blocks.iter().map(|b| crate::agent::name(d, b, true)).collect();
        c = c.child(
            crate::say::text(look.tf("quoted_in", &[("what", &names.join(", "))]))
                .font(look.page.text.note)
                .color(look.k.c.text_faint)
                .wrap(),
        );
    }
    c
}

/// Above the reply field: the words it answers, and the button that drops them.
pub(crate) fn reply_words(s: &Window, thread: &folio_core::ThreadId, look: Look) -> Option<El> {
    let words = s.reply_about.get(thread)?;
    let id = thread.clone();
    let key = format!("drop-quote-{thread}");
    let drop = panels::sign(
        &key,
        &icons::CLOSE,
        look.tr("quote_drop"),
        look,
        move |s: &mut Window| s.drop_reply_words(&id),
    );
    let line = row().w_full().gap(look.page.space.inline).items_start();
    Some(
        line.key(format!("reply-words-{thread}"))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(quoted(s, words, format!("reply-quote-{thread}"), look)),
            )
            .child(drop),
    )
}
