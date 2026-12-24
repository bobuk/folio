//! A picture of a file's window without opening one, for the README:
//! `cargo run -p folio --example snapshot -- docs/example.md --snap docs/window.png`
//! (Rune's flags: `--size 960x860`, `--theme dark`). CM.app's look is not read.
//! `list` in place of the file draws the list of documents, from the current folder. With
//! `--tasks` after the file it is the preview of the tasks of a finished document.

use std::sync::Arc;

use folio::host::Home;
use folio::host::tasks::Desk;
use folio::host::tasks::desk::WindowDesk;
use folio::host::tasks::programs::Installed;
use folio::list_window::ListHost;
use folio::window::FileHost;
use folio_ui::{Lang, Options};

fn main() {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("usage: snapshot FILE|list --snap OUT.png");
    let options = Options {
        lang: Lang::En,
        ..Options::default()
    };
    let mut rest: Vec<String> = args.collect();
    let home = Home::from_env().expect("a home folder");
    if file == "list" {
        let from = std::env::current_dir().ok();
        return folio_ui::run_list(ListHost::new(&home, from.as_deref()), options, rest);
    }
    let doc = home.doc(file.as_ref()).expect("a document");
    let host = FileHost::new(&doc);
    if rest.first().is_some_and(|a| a == "--tasks") {
        rest.remove(0);
        let desk = Desk::new(&doc, Arc::new(Installed::none()));
        folio_ui::run_tasks(host.with_tasks(WindowDesk::new(desk)), options, rest);
    } else {
        folio_ui::run_with_args(host, options, rest);
    }
}
