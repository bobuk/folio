//! folio-ui: the window of one folio document on Rune (SPEC §7). It gets snapshots from a
//! [`Host`] and sends the person's ops through it; it never reads files.
//!
//! ```no_run
//! use folio_ui::{MemoryHost, Options, run};
//! # let doc = folio_core::Document::default();
//! run(MemoryHost::new(doc, folio_core::Policy::standalone()), Options::default());
//! ```
//!
//! With words selected, a letter or Tab opens the comment on them; every word that is read can be
//! selected. Keys: ⌘Enter sends a question or a reply, ⌘W closes, ⌘D is «Готово»; where the host takes
//! instructions ([`Host::instructions`]), ⌘⇧I makes a message an instruction and back. A host may
//! turn on more ([`Host::outline`], [`Host::search`], [`Host::attention`]): ⇧⌘O the outline, ⌘F
//! the search, ⇧⌘J the next thing that holds Done, ⌘/ the list of all keys. Where it keeps
//! the versions of the blocks ([`Host::history`]), ⌘Z outside a field takes back the last action.
//!
//! A host adds its own parts (a header, a side column, its footer action, an overlay, keys,
//! links) through [`Parts`] and [`Window::with_parts`]; with none the window is folio's own.

mod agent;
pub mod anchor;
mod beside;
mod blockers;
mod blocks;
pub mod call;
pub mod changes;
mod clean_copy;
pub mod completion;
mod composer;
mod decision;
pub mod document_list;
mod done;
pub mod edit;
mod footer;
mod history;
pub mod host;
mod icons;
mod instructions;
mod leaves;
pub mod links;
pub mod look;
mod marks;
mod media;
mod motion;
mod navigation;
pub mod notifications;
mod option_row;
mod ordinary;
mod panels;
mod parts;
mod pick;
mod picked;
mod pieces;
mod places;
mod quotation;
mod reattach;
pub mod sample;
mod say;
mod search;
mod selection;
mod send;
pub mod share;
mod signs;
pub mod status;
pub mod suggest;
pub mod tasks;
pub mod texts;
mod threads;
mod undo;
mod unfinished;
mod view;
pub mod win;

use rune::{App, AppSpec, Key, KeyEvent, Tx};

pub use document_list::List;

pub use blockers::holds;
pub use completion::{After, Completed, CompletionDesk, CompletionPanel, OnEnd, OpenAgain, run_completion};
pub use done::CALM;

pub use call::{Action, Call, CallError, Calling, Failure, Offer, Run, Terms, Unfit};
pub use edit::{Editor, Writes};
pub use folio_core::markdown::{Checklist, Include, ListOption, LostChoice};
pub use folio_look;
pub use folio_look::{MainButton, Mode, Page, Saved, Spacing, Surface, Texts, ThemeId};
pub use host::{
    AgentStatus, Applied, DocumentGroup, DocumentRow, Host, MemoryHost, Notify, PickWork, Rewriting, Snapshot, Working,
};
pub use links::{FileRef, Link};
pub use look::{Look, LookChoice};
pub use media::image::{ImageFile, ImageFiles, local as local_image};
pub use media::schedule::{Job, Jobs, Limits, Threads};
pub use media::{MediaWork, Reason};
pub use motion::Motion;
pub use notifications::{
    Notification, NotificationDesk, NotificationMode, NotificationTarget, NotificationTrouble, Raise, Waits,
};
pub use parts::{NoParts, Parts, block_key, scroll_to};
pub use share::{Device, Helper, Invitation, Invited, ShareAct, ShareDesk, ShareError, Sharing};
pub use tasks::{TaskDesk, TaskWork};
pub use texts::Lang;
pub use unfinished::{Place, Unfinished};
pub use win::{Composer, Options, Shown, Window};

/// How much code, how large a diagram or an image is drawn, and how much is made and kept at once
/// (docs/format.md has these numbers).
pub mod limits {
    pub use crate::media::code::MAX_BYTES as CODE_BYTES;
    pub use crate::media::image::{
        MAX_FILE as IMAGE_BYTES, MAX_PIXELS as KEPT_PIXELS, MAX_SIDE as KEPT_SIDE, MAX_SOURCE_PIXELS as IMAGE_PIXELS,
        MAX_SOURCE_SIDE as IMAGE_SIDE,
    };
    pub use crate::media::mermaid::{
        MAX_BYTES as DIAGRAM_BYTES, MAX_EDGES as DIAGRAM_ARROWS, MAX_NODES as DIAGRAM_BOXES,
    };
    pub use crate::media::{LIMITS as WORK, MARGIN as NEAR};
}

/// folio's icon: a PNG, 512 × 512, clear around its rounded square.
pub const ICON: &[u8] = include_bytes!("../assets/icon.png");

/// folio's icon in the Dock and the app switcher (macOS), on the window elsewhere. Only for
/// folio's own windows: a host with parts is an app with an icon of its own.
fn own_icon() {
    // Without it the window works the same.
    let _ = rune::set_app_icon(ICON);
}

/// The window's spec; [`App::init`] gives it a [`Window`].
pub fn spec() -> AppSpec<Window> {
    AppSpec {
        min_size: Some((560.0, 420.0)),
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        setup: Some(|s, waker| s.start(waker)),
        poll: Some(|s, _, tx| s.poll(tx)),
        on_key: Some(on_key),
        ..AppSpec::without_init("folio", (960.0, 860.0), view::root)
    }
}

/// The host's keys first ([`Parts::on_key`]); then those of a question at a selection
/// ([`composer::on_key`]) and the panels'; ⌘W closes, ⌘D is Done (only when nothing holds it; else
/// it leads to what does, where the host has that). Esc closes the question about calling the agent, and the
/// panel about other devices.
pub fn on_key(s: &mut Window, ev: &KeyEvent, tx: &mut Tx) -> bool {
    s.changes.sight.act(tx);
    if s.parts().on_key(s, ev, tx) {
        return true;
    }
    if s.tasks_key(ev) {
        return true;
    }
    let reading = !s.tasks_open();
    if reading && (composer::on_key(s, ev, tx) || s.undo_key(ev, tx) || s.nav_key(ev, tx)) {
        return true;
    }
    // From a field Esc is the field's.
    let ours = tx.focused().is_none_or(|k| k.starts_with("call-"));
    if ev.key == Key::Escape && ours && s.panel.is_some() {
        s.close_call();
        return true;
    }
    // From its field too: what is typed there is no words of the person.
    let ours = tx.focused().is_none_or(|k| k.starts_with("share-"));
    if ev.key == Key::Escape && ours && s.close_share() {
        return true;
    }
    if ev.is_command('w') {
        s.finish_pick(None);
        s.keep_typed();
        tx.close_window();
        return true;
    }
    if ev.is_command('d') {
        s.finish(tx);
        return true;
    }
    false
}

/// For [`App::on_focus`]: the window hears at once that the person came to it or left. Without this a
/// window with notifications hears it with its next frame.
pub fn on_focus(s: &mut Window, on: bool, _: &mut Tx) {
    s.notifications.focus(on);
}

/// The app of a window over `host`; a pressed notification may bring the window to the front with
/// the token it came with.
fn app(host: impl Host, options: Options, more: impl FnOnce(Window) -> Window + 'static) -> App<Window> {
    let desk = host.notifications();
    let app = App::new(spec())
        .on_focus(on_focus)
        .init(move || more(Window::new(host, options)));
    if let Some(desk) = desk {
        let handle = app.handle();
        desk.raise_by(std::sync::Arc::new(move |token| handle.activate(token)));
    }
    app
}

/// Opens the window over `host` and runs until it closes. Call it on the main thread; the host
/// may notify from any thread. Rune reads its own flags (`--snap`, `--size`, `--theme
/// dark|light`) from the process's arguments.
pub fn run(host: impl Host, options: Options) {
    own_icon();
    app(host, options, |w| w).run();
}

/// [`run`] with a host's own parts; the app's icon stays the host's.
pub fn run_with_parts(host: impl Host, options: Options, parts: impl Parts) {
    app(host, options, |w| w.with_parts(parts)).run();
}

/// [`run`] for a program with flags of its own: Rune reads none from the process's arguments.
pub fn run_with_args(host: impl Host, options: Options, rune_args: Vec<String>) {
    own_icon();
    app(host, options, |w| w).args(rune_args).run();
}

/// Opens the window with the list of the host's documents ([`Host::documents`]) and runs until
/// it closes. `rune_args`: as in [`run_with_args`].
pub fn run_list(host: impl Host, options: Options, rune_args: Vec<String>) {
    own_icon();
    App::new(document_list::spec())
        .args(rune_args)
        .init(move || List::new(host, options))
        .run();
}

/// [`run_list`] for an app the system may have started for a press on a notification. The window
/// comes after `wait`; when `taken` says then that the press was answered, the app ends without one.
pub fn run_list_unless(
    host: impl Host,
    options: Options,
    rune_args: Vec<String>,
    wait: std::time::Duration,
    taken: impl Fn() -> bool + Send + 'static,
) {
    own_icon();
    let app = App::new(document_list::spec())
        .args(rune_args)
        .init(move || List::new(host, options))
        .on_close(|_, tx| tx.quit())
        .windowless();
    let handle = app.handle();
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        if taken() { handle.quit() } else { handle.open() }
    });
    app.run();
}

/// [`run_with_args`] for a finished document, with the preview of its tasks open.
pub fn run_tasks(host: impl Host, options: Options, rune_args: Vec<String>) {
    own_icon();
    app(host, options, Window::with_tasks_open).args(rune_args).run();
}

#[cfg(test)]
mod tests {
    use super::ICON;

    /// Windows and Linux ask for a square of 256 px or more.
    #[test]
    fn the_icon_is_a_square_png_of_256_px_or_more() {
        assert_eq!(&ICON[..8], b"\x89PNG\r\n\x1a\n");
        let side = |at: usize| u32::from_be_bytes(ICON[at..at + 4].try_into().unwrap());
        let (w, h) = (side(16), side(20));
        assert_eq!(w, h);
        assert!(w >= 256, "{w} px");
    }
}
