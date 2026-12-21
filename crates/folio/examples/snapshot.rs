//! A picture of a file's window without opening one, for the README:
//! `cargo run -p folio --example snapshot -- docs/example.md --snap docs/window.png`
//! (Rune's flags: `--size 960x860`, `--theme dark`). CM.app's look is not read.

use folio::window::FileHost;
use folio_ui::{Lang, Options};

fn main() {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("usage: snapshot FILE --snap OUT.png");
    let options = Options {
        lang: Lang::En,
        ..Options::default()
    };
    folio_ui::run_with_args(FileHost::new(file.as_ref()), options, args.collect());
}
