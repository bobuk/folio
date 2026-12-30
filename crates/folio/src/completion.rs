//! The panel after Done on macOS (SPEC §7): the window ends, and another folio, `folio open
//! --completed`, shows the panel until it goes away. Its button opens the document again where the
//! list and the notifications open one ([`Router::bring`]), so a document has one window.
//! What the panel looks like, and how long it stays, is folio-ui's.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::sync::Arc;

use clap::ValueEnum;
use folio_core::{Kind, Op};
use folio_ui::{After, Completed, CompletionDesk, Lang};

use crate::cli::LookArgs;
use crate::host::{self, DocFile, Result};
use crate::notifications::Router;
use crate::window::{Prefs, titled};
use crate::{list_window, look};

/// Starts the panel's process with these arguments.
pub type Start = Arc<dyn Fn(&[OsString]) -> io::Result<()> + Send + Sync>;

/// The panels of one document's window.
pub struct Panels {
    file: DocFile,
    look: LookArgs,
    start: Start,
}

impl Panels {
    pub fn new(file: &DocFile, look: &LookArgs, start: Start) -> Panels {
        Panels {
            file: file.clone(),
            look: look.clone(),
            start,
        }
    }
}

/// The panels of this system; `None`: the window ends with no panel, and the document is opened
/// again from the list.
pub fn desk(file: &DocFile, look: &LookArgs) -> Option<Arc<dyn CompletionDesk>> {
    cfg!(target_os = "macos").then(|| {
        let start = |args: &[OsString]| list_window::start(args);
        Arc::new(Panels::new(file, look, Arc::new(start))) as Arc<dyn CompletionDesk>
    })
}

impl CompletionDesk for Panels {
    /// The panel reads the title from the file: no words of a document are in the arguments.
    fn show(&self, _: Completed) {
        let mut args: Vec<OsString> = vec!["open".into(), "--completed".into()];
        args.extend(flags(&self.look).into_iter().map(OsString::from));
        args.extend(["--".into(), self.file.as_os_str().to_owned()]);
        if let Err(e) = (self.start)(&args) {
            eprintln!("folio: the document is done; its panel did not open: {e}");
        }
    }
}

/// The flags that give `look` again.
fn flags(look: &LookArgs) -> Vec<String> {
    let mode = look
        .mode
        .and_then(|m| Some(m.to_possible_value()?.get_name().to_owned()));
    let all = [
        ("--theme", look.theme.clone()),
        ("--mode", mode),
        ("--size", look.size.map(|n| n.to_string())),
    ];
    let given = all.into_iter().filter_map(|(flag, v)| Some([flag.to_owned(), v?]));
    given.flatten().collect()
}

/// «Открыть снова»: the document goes back to work and its window opens. When the window did not
/// open the first time, the document is not done any more, and only the window is left to open.
pub fn open_again(file: &DocFile, router: &Router, now: i64) -> std::result::Result<(), String> {
    let done = host::read(file).map_err(|e| e.to_string())?.doc.done();
    if done {
        host::apply(file, Op::person(Kind::Reopen), now).map_err(|e| e.to_string())?;
    }
    router.bring(file).map(|_| ()).map_err(|e| e.to_string())
}

/// This process is the panel until it goes away; on the main thread.
pub fn run(file: &DocFile, look: &LookArgs) -> Result<i32> {
    let choice = look::choice(look)?;
    let saved = Prefs::new(folio_look::cm_prefs_path()).look();
    let what = Completed {
        title: titled(file, host::read(file)?.doc).meta.title,
        lang: saved.as_ref().map_or_else(crate::lang, |l| Lang::of_code(&l.lang)),
        after: After::Reopen,
    };
    let (file, again) = (file.clone(), look.clone());
    let opener = move |p: &Path| {
        let mut args: Vec<OsString> = vec!["open".into()];
        args.extend(flags(&again).into_iter().map(OsString::from));
        args.extend(["--".into(), p.as_os_str().to_owned()]);
        list_window::start(&args)
    };
    let router = Router::new(file.home(), Arc::new(opener), host::now);
    let open = move || open_again(&file, &router, host::now());
    folio_ui::run_completion(what, (choice, saved.unwrap_or_default()), Arc::new(open));
    Ok(0)
}
