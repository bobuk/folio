//! A picture of a file's window without opening one, for the README:
//! `cargo run -p folio --example snapshot -- docs/example.md --snap docs/window.png`
//! (Rune's flags: `--size 960x860`, `--theme dark`). CM.app's look is not read.
//! `list` in place of the file draws the list of documents, from the current folder. With
//! `--tasks` after the file it is the preview of the tasks of a finished document, with `--share`
//! the access from other devices, of a computer made up for the picture. With `--notifications` it is
//! the modes of the notifications; the system is asked for nothing.

use std::sync::Arc;

use folio::host::home::Platform;
use folio::host::share::Share;
use folio::host::tasks::Desk;
use folio::host::tasks::desk::WindowDesk;
use folio::host::tasks::programs::Installed;
use folio::host::{DocFile, Home, now};
use folio::list_window::ListHost;
use folio::notifications::{self, WindowNotifications};
use folio::window::FileHost;
use folio_ui::{Lang, NotificationTrouble, Notify, Options, Window};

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
    if rest.first().is_some_and(|a| a == "--share") {
        rest.remove(0);
        let nobody = tempfile::tempdir().expect("a folder");
        let host = host.with_share(made_up(nobody.path(), &doc));
        let shared = move || {
            let mut w = Window::new(host, options);
            w.toggle_share();
            w.invite_device();
            w
        };
        rune::App::new(folio_ui::spec()).args(rest).init(shared).run();
    } else if rest.first().is_some_and(|a| a == "--notifications") {
        rest.remove(0);
        let nobody = tempfile::tempdir().expect("a folder");
        let home = Home::new(nobody.path(), None, Platform::HERE).expect("a home");
        let of = home.doc(&doc).expect("a document");
        let open = |_: &std::path::Path| Ok(());
        let desk = WindowNotifications::new(&of, Arc::new(Silent), Arc::new(open), now);
        let host = host.with_notifications(Arc::new(desk));
        let chosen = move || {
            let mut w = Window::new(host, options);
            w.toggle_notifications();
            w
        };
        rune::App::new(folio_ui::spec()).args(rest).init(chosen).run();
    } else if rest.first().is_some_and(|a| a == "--tasks") {
        rest.remove(0);
        let desk = Desk::new(&doc, Arc::new(Installed::none()));
        folio_ui::run_tasks(host.with_tasks(WindowDesk::new(desk)), options, rest);
    } else {
        folio_ui::run_with_args(host, options, rest);
    }
}

/// A system that hears of nothing.
struct Silent;

impl notifications::Platform for Silent {
    fn begin(&self, _: notifications::Pressed, _: Notify) {}
    fn deliver(&self, _: &notifications::Request) {}
    fn badge(&self, _: usize, _: bool) {}
    fn front(&self) {}
    fn trouble(&self) -> Option<NotificationTrouble> {
        None
    }
}

/// The sharing of nobody: a key and a device that exist for this picture, and no helper.
fn made_up(dir: &std::path::Path, doc: &DocFile) -> Share {
    let home = Home::new(dir, None, Platform::HERE).expect("a home");
    let share = Share::of(&home).with_program(None);
    let at = now();
    share.set_address("relay.example", at).expect("an address");
    share.enable(doc, at).expect("a shared document");
    let first = share.invite(doc, at).expect("an invitation");
    share.take(&first.id, at).expect("its secret");
    let phone = blindrelay::devices::NewDevice {
        key: blindrelay::keys::KeyPair::generate().public,
        name: "Ann's phone".into(),
        kind: "phone".into(),
        offer: first.id,
    };
    share.admit(&phone, at).expect("a device");
    share
}
