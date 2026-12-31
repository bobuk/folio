//! Done and the end of the window (SPEC §7): it is saved first, then the window closes and a panel
//! stays; what goes wrong leaves the window open. The panel is a fake here, and its own view runs
//! alone, on a clock of the test.

use std::sync::atomic::{AtomicUsize, Ordering};

use folio_ui::{After, Completed, CompletionDesk, CompletionPanel, LookChoice, Saved, completion};
use rune::{Mods, Runtime};

use super::*;

/// The panels that were shown, and whether the document was saved as done at that time.
#[derive(Default)]
pub struct Panels(Mutex<Vec<(Completed, bool)>>, Mutex<Option<SavingHost>>);

impl Panels {
    pub fn over(host: &mut SavingHost) -> Arc<Panels> {
        let p = Arc::new(Panels::default());
        *p.1.lock().unwrap() = Some(host.clone());
        host.panels = Some(p.clone());
        p
    }

    fn shown(&self) -> Vec<(Completed, bool)> {
        self.0.lock().unwrap().clone()
    }
}

impl CompletionDesk for Panels {
    fn show(&self, what: Completed) {
        let done = self.1.lock().unwrap().as_ref().unwrap().document().done();
        self.0.lock().unwrap().push((what, done));
    }
}

fn titled() -> Document {
    let mut d = open_doc();
    d.meta.title = Some("Tea for guests".into());
    d
}

/// Either of the two ways to Done.
#[derive(Clone, Copy, Debug)]
enum By {
    Button,
    Key,
}

fn finish(w: &mut Win, by: By) {
    match by {
        By::Button => w.press("done"),
        By::Key => w.cmd(Key::Command('d')),
    }
    w.settle();
}

fn opened(host: &SavingHost, close_on_done: bool) -> Win {
    match close_on_done {
        true => review(host.clone(), at_done),
        false => open_over(
            host.clone(),
            MemoryHost::new(Document::default(), Policy::standalone()),
            None,
            (980.0, 1400.0),
        ),
    }
}

#[rstest]
fn done_is_saved_then_the_window_closes_and_the_panel_stays(
    #[values(false, true)] close_on_done: bool,
    #[values(By::Button, By::Key)] by: By,
    #[values(false, true)] edits: bool,
) {
    let mut host = SavingHost::new(&titled(), if edits { LETS } else { Policy::standalone() });
    let panels = Panels::over(&mut host);
    let mut w = opened(&host, close_on_done);
    w.settle();
    // Nothing holds it, and that alone finishes nothing.
    assert!(!closes(&mut w) && !host.document().done() && panels.shown().is_empty());
    // It is saved with the press; then the window goes in 160 ms, and only then it closes.
    match by {
        By::Button => w.tap("done"),
        By::Key => w.rt.key(rune::KeyEvent {
            key: Key::Command('d'),
            mods: Mods {
                cmd: true,
                ..Mods::default()
            },
        }),
    }
    w.frames(5);
    assert_eq!((host.document().done(), host.saves()), (true, 1));
    let part = w.shown("kit-root");
    assert!(part > 0.0 && part < 1.0, "{part}");
    assert!(!closes(&mut w) && panels.shown().is_empty(), "it is still going");
    w.frames(7);
    assert!(closes(&mut w));
    let want = Completed {
        title: Some("Tea for guests".into()),
        lang: folio_ui::Lang::Ru,
        after: if edits { After::Open } else { After::Reopen },
    };
    assert_eq!(panels.shown(), [(want, true)]);
}

#[rstest]
fn a_failed_done_leaves_the_window_open_with_the_reason(
    #[values(false, true)] close_on_done: bool,
    #[values(By::Button, By::Key)] by: By,
) {
    let mut host = SavingHost::new(&titled(), Policy::standalone());
    let panels = Panels::over(&mut host);
    let mut w = opened(&host, close_on_done);
    host.breaks(Some("the disk is full"));
    match by {
        By::Button => w.tap("done"),
        By::Key => w.cmd(Key::Command('d')),
    }
    for _ in 0..15 {
        w.frames(1);
        assert_eq!(w.shown("kit-root"), 1.0, "it looks as if it went");
    }
    assert!(w.words("done-error").contains("the disk is full"));
    assert!(!closes(&mut w) && !host.document().done() && panels.shown().is_empty());
    host.breaks(None);
    finish(&mut w, by);
    assert!(!w.has("done-error") && closes(&mut w));
    assert_eq!((host.saves(), panels.shown().len()), (1, 1));
}

/// A document that was done before is open to be read; one finished elsewhere ends a review only,
/// and the window that did not finish it shows no panel.
#[rstest]
fn only_done_in_this_window_shows_the_panel(#[values(false, true)] close_on_done: bool) {
    let mut host = SavingHost::new(&done_doc(Author::Person), Policy::standalone());
    let panels = Panels::over(&mut host);
    let mut w = opened(&host, close_on_done);
    finish(&mut w, By::Key);
    assert!(!closes(&mut w) && w.has("reopen") && host.saves() == 0);
    w.press("reopen");
    assert!(!closes(&mut w) && !host.document().done() && w.has("done"));
    // Another program finishes it.
    host.apply(Op::person(Kind::Done { at: DONE_AT })).unwrap();
    w.settle();
    assert_eq!(closes(&mut w), close_on_done);
    assert!(panels.shown().is_empty());
}

/// How many times the panel asked its owner to take it away.
type Ends = Arc<AtomicUsize>;

/// The panel alone: `open` is what its button does.
fn panel(
    after: After,
    open: impl Fn() -> Result<(), String> + Send + Sync + 'static,
) -> (Runtime<CompletionPanel>, Ends) {
    let what = Completed {
        title: Some("Tea for guests".into()),
        lang: folio_ui::Lang::En,
        after,
    };
    let look = (LookChoice::default(), Saved::default());
    let ends = Ends::default();
    let count = ends.clone();
    let end = move || _ = count.fetch_add(1, Ordering::SeqCst);
    let mut rt = App::new(completion::spec())
        .init(move || CompletionPanel::new(what, look, Arc::new(open)).on_end(Arc::new(end)))
        .headless_runtime((380.0, 160.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt.frame(1.0);
    (rt, ends)
}

/// The panel went away once, and the app it is in heard nothing of it: that may be CM.
fn gone(rt: &mut Runtime<CompletionPanel>, ends: &Ends) -> bool {
    rt.frame(1.0);
    assert_eq!(rt.take_shell_request(), None, "the panel ends the app of its host");
    let n = ends.load(Ordering::SeqCst);
    assert_eq!(n, usize::from(rt.state.over()), "its owner heard it {n} times");
    rt.state.over()
}

fn press(rt: &mut Runtime<CompletionPanel>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no `{key}`"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.1);
}

fn says(rt: &Runtime<CompletionPanel>) -> String {
    let texts = rt.elements().into_iter().filter_map(|e| e.text);
    texts.collect::<Vec<_>>().join("|")
}

#[test]
fn the_panel_goes_away_by_itself_and_leaves_the_document_done() {
    let host = SavingHost::new(&done_doc(Author::Person), Policy::standalone());
    let opens = host.clone();
    let (mut rt, ends) = panel(After::Reopen, move || {
        opens
            .apply(Op::person(Kind::Reopen))
            .map(drop)
            .map_err(|e| e.to_string())
    });
    let words = says(&rt);
    assert!(
        words.contains("Tea for guests") && words.contains("Open again"),
        "{words}"
    );
    // One second has gone.
    rt.frame(completion::STAY - 1.1);
    assert!(!rt.state.over(), "it went too early");
    rt.frame(0.2);
    assert!(rt.state.over() && gone(&mut rt, &ends));
    assert!(
        host.document().done() && host.saves() == 0,
        "the end of the panel undid Done"
    );
}

/// The pointer over the panel keeps it, so a press does not come too late.
#[test]
fn the_button_of_the_panel_opens_the_document_again_once() {
    let host = SavingHost::new(&done_doc(Author::Person), Policy::standalone());
    let opens = host.clone();
    let (mut rt, ends) = panel(After::Reopen, move || {
        opens
            .apply(Op::person(Kind::Reopen))
            .map(drop)
            .map_err(|e| e.to_string())
    });
    let (x, y) = rt.find("completed-action").unwrap();
    rt.pointer_move(x, y);
    rt.frame(2.0);
    rt.frame(completion::STAY * 3.0);
    assert!(!rt.state.over(), "it went from under the hand");
    press(&mut rt, "completed-action");
    assert!(gone(&mut rt, &ends) && !host.document().done());
    assert_eq!(host.saves(), 1);
}

/// An app whose accepted document stays accepted opens it as it is.
#[test]
fn the_error_of_a_failed_return_stays_and_the_button_works_again() {
    let tries = Arc::new(Mutex::new(0));
    let count = tries.clone();
    let (mut rt, ends) = panel(After::Open, move || {
        let mut n = count.lock().unwrap();
        *n += 1;
        if *n == 1 { Err("no such file".into()) } else { Ok(()) }
    });
    let words = says(&rt);
    assert!(
        words.contains("Open document") && !words.contains("Open again"),
        "{words}"
    );
    press(&mut rt, "completed-action");
    assert_eq!(rt.state.error(), Some("no such file"));
    rt.pointer_move(-10.0, -10.0);
    rt.frame(completion::STAY * 5.0);
    assert!(
        !gone(&mut rt, &ends) && says(&rt).contains("no such file"),
        "the reason went away"
    );
    press(&mut rt, "completed-action");
    assert!(gone(&mut rt, &ends));
    assert_eq!(*tries.lock().unwrap(), 2);
}

/// Closed by the person, and before a host has anything to show.
#[test]
fn a_closed_panel_and_an_idle_one_are_away() {
    let (mut rt, ends) = panel(After::Open, || panic!("closing opened the document"));
    press(&mut rt, "completed-close");
    assert!(gone(&mut rt, &ends));
    let mut rt = App::new(completion::spec())
        .init(CompletionPanel::idle)
        .headless_runtime((380.0, 160.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt.frame(completion::STAY * 2.0);
    assert!(rt.find("completed").is_none() && rt.take_shell_request().is_none());
}
