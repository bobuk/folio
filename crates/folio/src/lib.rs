//! folio's binary as a library: the file host ([`host`]), the commands, and the window
//! over the file ([`window`], with the `window` feature).

pub mod cli;
pub mod commands;
pub mod host;
#[cfg(feature = "window")]
pub mod window;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Runs `printer` beside the window of `file` (on this, the main thread) and stops it when
/// the window closes. With no window feature, runs `printer` alone and says so.
pub fn open_window<F>(file: &Path, close_on_done: bool, printer: F, stop: &AtomicBool) -> host::Result<i32>
where
    F: FnOnce() -> host::Result<i32> + Send,
{
    #[cfg(feature = "window")]
    {
        std::thread::scope(|s| {
            let printing = s.spawn(printer);
            let options = folio_ui::Options {
                close_on_done,
                ..Default::default()
            };
            folio_ui::run(window::FileHost::new(file), options);
            stop.store(true, Ordering::SeqCst);
            printing.join().unwrap_or(Ok(0))
        })
    }
    #[cfg(not(feature = "window"))]
    {
        let _ = (file, close_on_done);
        stop.store(false, Ordering::SeqCst);
        eprintln!("folio: this build has no window; printing events only (as --no-window)");
        printer()
    }
}
