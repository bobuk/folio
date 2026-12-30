//! folio's binary as a library: the file host ([`host`]), the commands, and the window
//! over the file ([`window`], with the `window` feature).

#[cfg(feature = "window")]
use std::sync::Arc;

pub mod agent;
pub mod cli;
pub mod commands;
#[cfg(feature = "window")]
pub mod completion;
pub mod host;
#[cfg(feature = "window")]
pub mod list_window;
#[cfg(feature = "window")]
pub mod look;
#[cfg(feature = "window")]
pub mod notifications;
pub mod relay;
#[cfg(feature = "window")]
pub mod window;

/// What a window is opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Document,
    /// A review: the window ends with the document, or with the preview of its tasks when the
    /// person asked for them.
    Review,
    /// The tasks of a finished document.
    Tasks,
}

/// Opens the window of `file` on this, the main thread, until the person closes it. It looks as
/// CM.app, with `look` over it. What the person had sent goes on to its end first.
#[cfg(feature = "window")]
pub fn open_window(file: &host::DocFile, show: Show, look: &cli::LookArgs) -> host::Result<i32> {
    let options = folio_ui::Options {
        lang: lang(),
        close_on_done: show == Show::Review,
        look: look::choice(look)?,
    };
    let env = std::env::vars_os().collect();
    let desk = host::tasks::desk::WindowDesk::new(host::tasks::Desk::installed(file, &env));
    let share = host::share::Share::of(file.home());
    let file_host = window::FileHost::new(file)
        .with_prefs(folio_look::cm_prefs_path())
        .with_tasks(desk.clone())
        .with_share(share.clone())
        .with_completion(completion::desk(file, look));
    let notices = notifications::platform()
        .map(|p| notifications::WindowNotifications::new(file, p, Arc::new(list_window::open_window), host::now));
    let file_host = match &notices {
        Some(n) => file_host.with_notifications(Arc::new(n.clone())),
        None => file_host,
    };
    // A helper the computer ended comes back while a document is shared. The window does not wait
    // for it, and shows what became of it.
    std::thread::spawn(move || share.ensure());
    #[cfg(unix)]
    let file_host = file_host.with_calls(host::call::Calls::from_env(file.home()));
    // folio's own flags are not Rune's.
    match show {
        Show::Tasks => folio_ui::run_tasks(file_host, options, Vec::new()),
        _ => folio_ui::run_with_args(file_host, options, Vec::new()),
    }
    if let Some(n) = notices {
        folio_ui::NotificationDesk::close(&n);
    }
    desk.finish();
    Ok(0)
}

/// This build has no window: it says so.
#[cfg(not(feature = "window"))]
pub fn open_window(_: &host::DocFile, show: Show, _: &cli::LookArgs) -> host::Result<i32> {
    let words = "this build has no window";
    if show == Show::Tasks {
        return Err(host::HostError::Refused(format!(
            "{words}; `folio tasks --json` shows the tasks"
        )));
    }
    eprintln!("folio: {words}");
    Ok(0)
}

/// The panel of a document whose window ended with Done, until it goes away.
pub fn open_completed(file: &host::DocFile, look: &cli::LookArgs) -> host::Result<i32> {
    #[cfg(feature = "window")]
    return completion::run(file, look);
    #[cfg(not(feature = "window"))]
    open_window(file, Show::Document, look)
}

/// The system's language; CM.app's goes over it, when CM is there.
#[cfg(feature = "window")]
pub fn lang() -> folio_ui::Lang {
    folio_ui::Lang::of_locale(&sys_locale::get_locale().unwrap_or_default())
}

/// The list of documents, unfinished first: its window; without the window feature, the
/// unfinished ones on stdout.
pub fn open_list() -> host::Result<i32> {
    #[cfg(feature = "window")]
    {
        let home = host::Home::from_env()?;
        let here = std::env::current_dir().ok();
        let list = list_window::ListHost::new(&home, here.as_deref()).with_prefs(folio_look::cm_prefs_path());
        let options = folio_ui::Options {
            lang: lang(),
            ..folio_ui::Options::default()
        };
        let router = notifications::Router::new(&home, Arc::new(list_window::open_window), host::now);
        notifications::run_list(list, options, router);
        Ok(0)
    }
    #[cfg(not(feature = "window"))]
    commands::list::list(host::catalog::Group::Open, "", false)
}
