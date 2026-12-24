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

/// What a window is opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Document,
    /// A review: the window ends with the document, or with the preview of its tasks.
    Review,
    /// The tasks of a finished document.
    Tasks,
}

/// Opens the window of `file` on this, the main thread, until the person closes it. It looks as
/// CM.app, with `look` over it. What the person had sent goes on to its end first.
#[cfg(feature = "window")]
pub fn open_window(file: &Path, show: Show, look: &cli::LookArgs) -> host::Result<i32> {
    let options = folio_ui::Options {
        // CM.app's language goes over it, when CM is there.
        lang: folio_ui::Lang::of_locale(&sys_locale::get_locale().unwrap_or_default()),
        close_on_done: show == Show::Review,
        look: look::choice(look)?,
    };
    let env = std::env::vars_os().collect();
    let desk = host::tasks::desk::WindowDesk::new(host::tasks::Desk::installed(file, &env));
    let file_host = window::FileHost::new(file)
        .with_prefs(folio_look::cm_prefs_path())
        .with_tasks(desk.clone());
    #[cfg(unix)]
    let file_host = file_host.with_calls(host::call::Calls::from_env());
    // folio's own flags are not Rune's.
    match show {
        Show::Tasks => folio_ui::run_tasks(file_host, options, Vec::new()),
        _ => folio_ui::run_with_args(file_host, options, Vec::new()),
    }
    desk.finish();
    Ok(0)
}

/// This build has no window: it says so.
#[cfg(not(feature = "window"))]
pub fn open_window(_: &Path, show: Show, _: &cli::LookArgs) -> host::Result<i32> {
    let words = "this build has no window";
    if show == Show::Tasks {
        return Err(host::HostError::Refused(format!(
            "{words}; `folio tasks --json` shows the tasks"
        )));
    }
    eprintln!("folio: {words}");
    Ok(0)
}
