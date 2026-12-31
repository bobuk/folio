//! What a host adds to the window (SPEC §7): its own parts in fixed places of the page, its
//! keys, its ticks, and where links in the words go. Every method has a default that adds
//! nothing, so the window with no parts is folio's standalone window.
//!
//! A part is built from the window's state and the look; its presses get the window
//! (`&mut Window`), so a host keeps its own state behind an `Rc` its parts capture. What moves in a
//! part asks [`Window::motion`] how much it may: the host's word and the system's Reduce Motion in one.

use folio_core::Block;
use rune::{El, KeyEvent, Tx, Waker};

use crate::links::Link;
use crate::look::Look;
use crate::win::Window;

/// A host's parts of the window. Give them with [`Window::with_parts`].
pub trait Parts: 'static {
    /// Above the title: a label, links to the host's own windows, the host's errors.
    fn header(&self, s: &Window, look: Look) -> Option<El> {
        let _ = (s, look);
        None
    }

    /// After the TL;DR and the preamble, before the blocks.
    fn after_tldr(&self, s: &Window, look: Look) -> Option<El> {
        let _ = (s, look);
        None
    }

    /// A column on the right of the text, from its top (CM's decisions). [`scroll_to`] takes
    /// the page to a block.
    fn side(&self, s: &Window, look: Look) -> Option<El> {
        let _ = (s, look);
        None
    }

    /// Under the words of block `b`, before its threads (CM's prototype pictures).
    fn under_block(&self, s: &Window, b: &Block, look: Look) -> Option<El> {
        let _ = (s, b, look);
        None
    }

    /// The footer's main action, in place of «Готово ⌘D» (or, after Done, of «Открыть снова»):
    /// the host's own button and its state ([`crate::look::done_button`] draws it as folio's). It
    /// calls [`Window::finish`], as ⌘D does. folio's list of what holds Done stays beside it.
    fn action(&self, s: &Window, look: Look) -> Option<El> {
        let _ = (s, look);
        None
    }

    /// The host finishes the document its own way (CM accepts a Draft) in place of folio's Done. The
    /// window calls it for ⌘D and [`Window::finish`], only when nothing holds the document and no
    /// words of the person would be lost. `Ok`: the window closes; an error stands at the button and
    /// the window stays. `None`: folio's Done.
    fn done(&self, s: &mut Window) -> Option<Result<(), String>> {
        let _ = s;
        None
    }

    /// The footer's words after Done, in place of «Готово: документ закрыт».
    fn done_line(&self, s: &Window, look: Look) -> Option<String> {
        let _ = (s, look);
        None
    }

    /// Over the page, under the window's own edges (a picture open full size).
    fn overlay(&self, s: &Window, look: Look) -> Option<El> {
        let _ = (s, look);
        None
    }

    /// A key before folio's own (⌘W, ⌘D); true when the host took it.
    fn on_key(&self, s: &mut Window, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let _ = (s, ev, tx);
        false
    }

    /// A press on a link in the words; true when the host opened it. Else folio opens a written
    /// link in the browser and a place in a file with the system's opener, from
    /// [`crate::Host::files_root`].
    fn open_link(&self, s: &mut Window, link: &Link, tx: &mut Tx) -> bool {
        let _ = (s, link, tx);
        false
    }

    /// Once, when the window starts: wake it with `waker` when the host's own parts change.
    fn start(&self, waker: Waker) {
        let _ = waker;
    }

    /// Every poll, after folio's (`moved`: a new snapshot came); true when the view must be
    /// built again. Ask for the next tick with `tx.wake_after`.
    fn poll(&self, s: &mut Window, moved: bool, tx: &mut Tx) -> bool {
        let _ = (s, moved, tx);
        false
    }
}

/// No parts: folio's standalone window.
pub struct NoParts;

impl Parts for NoParts {}

/// The key of block `id` on the page.
pub fn block_key(id: &str) -> String {
    format!("block-{id}")
}

/// Takes the page to block `id` (a press in the side column).
pub fn scroll_to(tx: &mut Tx, id: &str) {
    tx.scroll_into_view(block_key(id));
}
