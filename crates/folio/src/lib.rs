//! folio's binary as a library: the file host ([`host`]), the commands, and the window
//! over the file ([`window`], with the `window` feature).

pub mod agent;
pub mod cli;
pub mod commands;
pub mod host;
#[cfg(feature = "window")]
pub mod look;
#[cfg(feature = "window")]
pub mod window;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Runs `printer` beside the window of `file` (on this, the main thread) and stops it when
/// the window closes. The window looks as CM.app, with `look` over it. With no window feature,
/// runs `printer` alone and says so.
pub fn open_window<F>(
    file: &Path,
    close_on_done: bool,
    look: &cli::LookArgs,
    printer: F,
    stop: &AtomicBool,
) -> host::Result<i32>
where
    F: FnOnce() -> host::Result<i32> + Send,
{
    #[cfg(feature = "window")]
    {
        let options = folio_ui::Options {
            // CM.app's language goes over it, when CM is there.
            lang: folio_ui::Lang::of_locale(&sys_locale::get_locale().unwrap_or_default()),
            close_on_done,
            look: look::choice(look)?,
        };
        let file_host = window::FileHost::new(file).with_prefs(folio_look::cm_prefs_path());
        #[cfg(unix)]
        let file_host = file_host.with_calls(host::call::Calls::from_env());
        std::thread::scope(|s| {
            let printing = s.spawn(printer);
            // folio's own flags are not Rune's.
            folio_ui::run_with_args(file_host, options, Vec::new());
            stop.store(true, Ordering::SeqCst);
            printing.join().unwrap_or(Ok(0))
        })
    }
    #[cfg(not(feature = "window"))]
    {
        let _ = (file, close_on_done, look);
        stop.store(false, Ordering::SeqCst);
        eprintln!("folio: this build has no window; printing events only (as --no-window)");
        printer()
    }
}
