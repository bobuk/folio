//! The window with no parts is folio's standalone window: the same keyed parts in the same
//! order as before hosts could add their own (the snapshot was taken on folio-ui before the
//! parts came). New: the row of an own answer under each decision (`own-*`), and the keys of a
//! block's head (`top-*`) and of the place of its words (`body-*`), which draw nothing.

use folio_core::Policy;
use folio_ui::{MemoryHost, Options, Window, sample};
use rune::{App, Env};

fn clock() -> i64 {
    1_000_000
}

#[test]
fn with_no_parts_the_window_has_the_parts_it_had() {
    let host = MemoryHost::new(sample::document(), Policy::standalone());
    let mut rt = App::new(folio_ui::spec())
        .init(move || Window::with_clock(host, Options::default(), clock))
        .headless_runtime((980.0, 2600.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(2.0);
    let keys: Vec<String> = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.key)
        .filter(|k| !["own-", "top-", "body-"].iter().any(|new| k.starts_with(new)))
        .collect();
    insta::assert_snapshot!(keys.join("\n"));
}
