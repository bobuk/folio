//! folio-ui: the window of one folio document on Rune (SPEC §7). It gets snapshots from a
//! [`Host`] and sends the person's ops through it; it never reads files.
//!
//! ```no_run
//! use folio_ui::{MemoryHost, Options, run};
//! # let doc = folio_core::Document::default();
//! run(MemoryHost::new(doc, folio_core::Policy::standalone()), Options::default());
//! ```
//!
//! Keys: ⌘Enter sends a question or a reply, ⌘W closes, ⌘D is «Готово».

pub mod anchor;
mod blocks;
mod composer;
pub mod host;
mod look;
mod marks;
mod pick;
pub mod sample;
pub mod status;
pub mod suggest;
pub mod texts;
mod threads;
mod view;
pub mod win;

use rune::{App, AppSpec, KeyEvent, Tx};

pub use host::{AgentStatus, Host, MemoryHost, Notify, Snapshot, Working};
pub use texts::Lang;
pub use view::holds;
pub use win::{Composer, Options, Shown, Window};

/// The window's spec; [`App::init`] gives it a [`Window`].
pub fn spec() -> AppSpec<Window> {
    AppSpec {
        min_size: Some((560.0, 420.0)),
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        setup: Some(|s, waker| s.start(waker)),
        poll: Some(|s, _, tx| s.poll(tx)),
        on_key: Some(on_key),
        ..AppSpec::without_init("folio", (980.0, 860.0), view::root)
    }
}

/// ⌘W closes, ⌘D is Done (only when nothing holds it).
pub fn on_key(s: &mut Window, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.is_command('w') {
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
/// may notify from any thread.
pub fn run(host: impl Host, options: Options) {
    App::new(spec()).init(move || Window::new(host, options)).run();
}
