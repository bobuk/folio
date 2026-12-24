//! When a change counts as read: the person did something in the active window, and then saw its
//! place for a whole second.

use folio_ui::{Host, Notify, Snapshot};
use rune::{Key, Mods};

use super::*;

const NONE: [&str; 0] = [];

fn text(t: &str) -> Document {
    doc(vec![text_block("a", t), text_block("z", "Other words.")])
}

fn one() -> Win {
    opened(&text("one old"), &text("one new"))
}

#[test]
fn opening_and_refreshing_read_nothing() {
    let mut w = one();
    pass(&mut w, 5.0);
    w.host
        .set_changes(text("one new"), changes(&text("one old"), &text("one new"), "v1"));
    pass(&mut w, 5.0);
    assert_eq!(unread(&w), ["a"]);
}

#[test]
fn a_change_is_read_after_an_act_and_a_whole_second_on_the_screen() {
    let mut w = one();
    tap(&mut w, "md-z");
    pass(&mut w, 0.9);
    assert_eq!(unread(&w), ["a"]);
    pass(&mut w, 0.3);
    assert_eq!(unread(&w), NONE);
    assert!(!w.has("mark-a") && !w.has("changes-next"));
    // A key is an act too.
    let mut w = one();
    w.rt.key(rune::KeyEvent {
        key: Key::Down,
        mods: Mods::default(),
    });
    pass(&mut w, 1.3);
    assert_eq!(unread(&w), NONE);
}

#[test]
fn a_window_that_is_not_active_reads_nothing() {
    let mut w = one();
    tap(&mut w, "md-z");
    pass(&mut w, 0.5);
    w.rt.window_focus(false);
    pass(&mut w, 5.0);
    assert_eq!(unread(&w), ["a"]);
    // Active again, it waits for the person again.
    w.rt.window_focus(true);
    pass(&mut w, 5.0);
    assert_eq!(unread(&w), ["a"]);
    tap(&mut w, "md-z");
    pass(&mut w, 1.3);
    assert_eq!(unread(&w), NONE);
}

/// `far` changed below what the window shows.
fn long() -> Win {
    let side = |t: &str| {
        doc(vec![
            text_block("top", &LINE.repeat(40)),
            text_block("far", t),
            text_block("end", &LINE.repeat(40)),
        ])
    };
    opened_with(changes(&side("old"), &side("new"), "v1"), &side("new"), WIDE)
}

/// Turns the wheel: the page goes `dy` down.
fn scroll(w: &mut Win, dy: f32) {
    let [x, y, width, height] = w.rect("page");
    w.rt.wheel(x + width / 2.0, y + height / 2.0, -dy);
    frame(w, 0.02);
}

#[test]
fn a_change_below_the_page_or_scrolled_past_is_not_read() {
    let mut w = long();
    tap(&mut w, "md-top");
    pass(&mut w, 3.0);
    assert_eq!(unread(&w), ["far"], "it is not on the screen");
    let far = w.top("block-far");
    // It flies by, there and back, and never stays for a second.
    for _ in 0..4 {
        for part in [0.5, 0.5, 0.5, 0.5] {
            scroll(&mut w, far * part);
            frame(&mut w, 0.1);
        }
        scroll(&mut w, -far * 2.0);
        pass(&mut w, 0.3);
    }
    assert_eq!(unread(&w), ["far"]);
    let to = w.top("block-far") - 200.0;
    scroll(&mut w, to);
    pass(&mut w, 1.6);
    assert_eq!(unread(&w), NONE);
}

#[test]
fn a_second_with_a_break_is_not_a_second() {
    let mut w = long();
    let to = w.top("block-far") - 200.0;
    for _ in 0..3 {
        scroll(&mut w, to);
        pass(&mut w, 0.7);
        assert!(w.on_page("block-far"));
        scroll(&mut w, -to);
        pass(&mut w, 0.7);
    }
    assert_eq!(unread(&w), ["far"]);
}

#[test]
fn one_changed_line_is_enough_and_the_rest_of_a_long_block_is_not() {
    let side = |t: &str| {
        doc(vec![text_block(
            "a",
            &format!("{}{t}\n\n{}", LINE.repeat(40), LINE.repeat(40)),
        )])
    };
    let mut w = opened_with(
        changes(&side("The old line."), &side("The new line."), "v1"),
        &side("The new line."),
        WIDE,
    );
    tap(&mut w, "md-a");
    pass(&mut w, 3.0);
    assert_eq!(unread(&w), ["a"], "the block shows, its changed line does not");
    let to = w.top("changed-1-a") - 300.0;
    scroll(&mut w, to);
    pass(&mut w, 1.6);
    assert_eq!(unread(&w), NONE);
}

#[test]
fn a_page_under_a_panel_is_not_seen() {
    let mut w = one();
    tap(&mut w, "nav-help");
    pass(&mut w, 3.0);
    assert!(w.has("help"));
    assert_eq!(unread(&w), ["a"]);
    w.key(Key::Escape, Mods::default());
    pass(&mut w, 1.3);
    assert_eq!(unread(&w), NONE);
}

#[test]
fn a_newer_version_waits_for_its_own_act_and_second() {
    let mut w = one();
    tap(&mut w, "md-z");
    pass(&mut w, 0.8);
    let newer = changes(&text("one old"), &text("one newer"), "v2");
    w.host.set_changes(text("one newer"), newer.clone());
    pass(&mut w, 5.0);
    assert_eq!(unread(&w), ["a"], "the act was before it came");
    tap(&mut w, "md-z");
    pass(&mut w, 1.3);
    assert_eq!(unread(&w), NONE);
    // The same version again goes on with the time it has.
    let mut w = one();
    tap(&mut w, "md-z");
    pass(&mut w, 0.8);
    w.host
        .set_changes(text("one new"), changes(&text("one old"), &text("one new"), "v1"));
    pass(&mut w, 0.4);
    assert_eq!(unread(&w), NONE);
}

#[test]
fn what_the_page_did_not_show_yet_is_not_read_with_the_rest() {
    let newer = || changes(&text("one old"), &text("one newer"), "v2");
    // The edit comes between the last frame and the press.
    let press = |key: &str| {
        let mut w = one();
        let (x, y) = w.rt.find(key).unwrap();
        w.host.set_changes(text("one newer"), newer());
        w.rt.pointer_down(x, y);
        w.rt.pointer_up(x, y);
        pass(&mut w, 0.5);
        w
    };
    let w = press("seen-all");
    assert_eq!(unread(&w), ["a"]);
    assert!(w.has("mark-a"));
    // The comparison is opened on the newer one, so the person sees what they read.
    let w = press("mark-a");
    assert_eq!(said(&w, "compare-text-a"), "one old newer");
    assert_eq!(unread(&w), NONE);
}

/// A host with a newer edit by the time it hears what was read.
struct Raced(MemoryHost, Document, Vec<BlockChange>);

impl Host for Raced {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn apply(&self, op: folio_core::Op) -> Result<folio_core::Changes, folio_core::Error> {
        self.0.apply(op)
    }

    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }

    fn changes(&self) -> Option<Result<Vec<BlockChange>, String>> {
        self.0.changes()
    }

    fn read_changes(&self, read: &[(String, String)]) -> Result<(), String> {
        if read[0].1 == "v1" {
            self.0.set_changes(self.1.clone(), self.2.clone());
        }
        self.0.read_changes(read)
    }
}

#[test]
fn a_newer_edit_stays_when_the_older_one_is_read_too_late() {
    let (was, now, newer) = (text("one old"), text("one new"), text("one newer"));
    let inner = MemoryHost::new(now.clone(), Policy::standalone());
    inner.set_changes(now.clone(), changes(&was, &now, "v1"));
    let host = Raced(inner.clone(), newer.clone(), changes(&was, &newer, "v2"));
    let mut w = open_host(host, inner, SIZE);
    w.rt.window_focus(true);
    pass(&mut w, 0.3);
    tap(&mut w, "mark-a");
    assert_eq!(unread(&w), ["a"]);
    assert_eq!(said(&w, "compare-text-a"), "one old new", "what the person opened");
    assert!(
        label(&w, "mark-a").ends_with(text_of("compare_show")),
        "the newer one waits"
    );
}

#[test]
fn mark_all_read_reads_what_the_page_shows() {
    let was = doc(vec![
        text_block("a", "old"),
        text_block("b", "gone"),
        text_block("c", "x"),
    ]);
    let now = doc(vec![
        text_block("a", "new"),
        text_block("c", "x"),
        text_block("d", "came"),
    ]);
    let mut w = opened(&was, &now);
    assert!(said(&w, "seen-all").contains('3'));
    tap(&mut w, "seen-all");
    assert_eq!(unread(&w), NONE);
    assert!(!w.has("seen-all") && !w.has("changes-next") && !w.has("gone-b"));
    assert_eq!(w.host.applied(), [], "nothing was written to the document");
    assert_eq!(w.host.document(), now);
}

#[test]
fn reading_leaves_the_document_and_what_waits_as_they_were() {
    let options = [("files", "x"), ("base", "y")];
    let was = doc(vec![decision("d", "Where?", &options, "")]);
    let now = doc(vec![decision("d", "Where to?", &options, "")]);
    let mut w = opened(&was, &now);
    let before = w.host.snapshot();
    let waits = said(&w, "nav-next");
    tap(&mut w, "mark-d");
    pass(&mut w, 2.0);
    let after = w.host.snapshot();
    assert_eq!(unread(&w), NONE);
    assert_eq!((after.document, after.readiness), (before.document, before.readiness));
    assert_eq!(said(&w, "nav-next"), waits);
    assert_eq!(w.host.applied(), []);
}

/// A host that follows the changes and cannot say any is read.
struct Broken(MemoryHost, std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl Host for Broken {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn apply(&self, op: folio_core::Op) -> Result<folio_core::Changes, folio_core::Error> {
        self.0.apply(op)
    }

    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }

    fn changes(&self) -> Option<Result<Vec<BlockChange>, String>> {
        self.0.changes()
    }

    fn read_changes(&self, _: &[(String, String)]) -> Result<(), String> {
        self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err("the disk is full".into())
    }
}

#[test]
fn a_host_that_cannot_keep_it_is_asked_once_and_the_window_says_why() {
    let now = text("one new");
    let inner = MemoryHost::new(now.clone(), Policy::standalone());
    inner.set_changes(now.clone(), changes(&text("one old"), &now, "v1"));
    let asked = std::sync::Arc::default();
    let mut w = open_host(Broken(inner.clone(), std::sync::Arc::clone(&asked)), inner, SIZE);
    w.rt.window_focus(true);
    pass(&mut w, 0.3);
    tap(&mut w, "md-z");
    pass(&mut w, 5.0);
    let times = || asked.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(times(), 1);
    assert!(said(&w, "changes-error").contains("the disk is full"));
    assert!(w.has("mark-a"));
    // The comparison opens all the same, and asks again.
    tap(&mut w, "mark-a");
    assert!(w.has("compare-a"));
    assert_eq!(times(), 2);
}
