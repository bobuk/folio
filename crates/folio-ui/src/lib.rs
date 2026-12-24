//! folio-ui: the window of one folio document on Rune (SPEC §7). It gets snapshots from a
//! [`Host`] and sends the person's ops through it; it never reads files.
//!
//! ```no_run
//! use folio_ui::{MemoryHost, Options, run};
//! # let doc = folio_core::Document::default();
//! run(MemoryHost::new(doc, folio_core::Policy::standalone()), Options::default());
//! ```
//!
//! Keys: ⌘Enter sends a question or a reply, ⌘W closes, ⌘D is «Готово»; where the host takes
//! instructions ([`Host::instructions`]), ⌘⇧I makes a message an instruction and back.
//!
//! A host adds its own parts (a header, a side column, its footer action, an overlay, keys,
//! links) through [`Parts`] and [`Window::with_parts`]; with none the window is folio's own.

mod agent;
pub mod anchor;
mod blocks;
mod composer;
pub mod edit;
pub mod host;
mod icons;
mod instructions;
pub mod links;
pub mod look;
mod marks;
mod parts;
mod pick;
pub mod sample;
pub mod status;
pub mod suggest;
pub mod texts;
mod threads;
mod unfinished;
mod view;
pub mod win;

use rune::{App, AppSpec, Key, KeyEvent, Tx};

pub use edit::{Editor, Writes};
pub use folio_look;
pub use folio_look::{MainButton, Mode, Page, Saved, Spacing, Surface, Texts, ThemeId};
pub use host::{AgentStatus, Host, MemoryHost, Notify, PickWork, Rewriting, Snapshot, Working};
pub use links::{FileRef, Link};
pub use look::{Look, LookChoice};
pub use parts::{NoParts, Parts, block_key, scroll_to};
pub use texts::Lang;
pub use unfinished::{Place, Unfinished};
pub use view::holds;
pub use win::{Composer, Options, Shown, Window};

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

/// The host's keys first ([`Parts::on_key`]); then ⌘W closes, ⌘D is Done (only when nothing
/// holds it). While a selection has its question open and the field has no focus yet, Tab goes to
/// the field, ⌘⇧I changes its kind and Esc closes it.
pub fn on_key(s: &mut Window, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.parts().on_key(s, ev, tx) {
        return true;
    }
    if tx.focused().is_none() && s.composer.as_ref().is_some_and(|c| c.mark.is_some()) {
        if ev.key == Key::Tab {
            s.in_ask = true;
            tx.focus("ask-field", true);
            return true;
        }
        if s.field_shortcut(None, ev) {
            return true;
        }
        if ev.key == Key::Escape && s.may_close(s.asking()) {
            s.close_ask();
            return true;
        }
    }
    if ev.is_command('w') {
        s.keep_typed();
        tx.close_window();
        return true;
    }
    if ev.is_command('d') {
        s.done();
        return true;
    }
    false
}

/// Opens the window over `host` and runs until it closes. Call it on the main thread; the host
/// may notify from any thread. Rune reads its own flags (`--snap`, `--size`, `--theme
/// dark|light`) from the process's arguments.
pub fn run(host: impl Host, options: Options) {
    own_icon();
    App::new(spec()).init(move || Window::new(host, options)).run();
}

/// [`run`] with a host's own parts; the app's icon stays the host's.
pub fn run_with_parts(host: impl Host, options: Options, parts: impl Parts) {
    App::new(spec())
        .init(move || Window::new(host, options).with_parts(parts))
        .run();
}

/// [`run`] for a program with flags of its own: Rune reads none from the process's arguments.
pub fn run_with_args(host: impl Host, options: Options, rune_args: Vec<String>) {
    own_icon();
    App::new(spec())
        .args(rune_args)
        .init(move || Window::new(host, options))
        .run();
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
