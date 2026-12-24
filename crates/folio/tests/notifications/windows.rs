//! What the open windows tell each other: the badge of all of them, and whose a press is.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use folio::host::{self, DocFile};
use folio::notifications::registry::{Posted, Registry, count};
use folio::notifications::{Platform, Press, Request, WindowNotifications};
use folio_core::{Kind, MessageKind, Op, ThreadId};
use folio_ui::{Notification, NotificationDesk, NotificationMode, Waits};

use crate::common::{Sandbox, sandbox};
use crate::fake::{Opened, System, Win, clock, press};

const PLAN: &str = "---\nfolio: 1\ntitle: Notes\n---\n\n## Goal {#goal}\n\nNotes stay here.\n";

fn waits(decisions: &[&str], threads: &[u32]) -> Waits {
    Waits {
        decisions: decisions.iter().map(|d| (*d).to_owned()).collect(),
        threads: threads.iter().map(|n| ThreadId::from_number(*n).unwrap()).collect(),
    }
}

fn plan(s: &Sandbox, name: &str) -> DocFile {
    std::fs::write(s.path().join(name), PLAN).unwrap();
    s.doc(name)
}

fn desk(doc: &DocFile, system: &System, opened: &Opened) -> WindowNotifications {
    WindowNotifications::new(doc, Arc::new(system.clone()), opened.opener(), clock)
}

/// One notification about `target`; gives its id.
fn notify(desk: &WindowNotifications, system: &System, target: &str) -> String {
    desk.deliver(&Notification {
        title: "Notes".into(),
        body: "New answers: 1".into(),
        targets: vec![target.parse().unwrap()],
    });
    system.asked().requests.last().unwrap().id.clone()
}

#[test]
fn the_badge_counts_different_places_of_all_open_windows() {
    let s = sandbox();
    let (a, b) = (plan(&s, "a.md"), plan(&s, "b.md"));
    let opened = Opened::default();
    // Each window is a folio of its own, with an icon of its own.
    let systems = [System::default(), System::default(), System::default()];
    let first = desk(&a, &systems[0], &opened);
    let second = desk(&b, &systems[1], &opened);
    let twin = desk(&a, &systems[2], &opened);
    let all = || {
        [&first, &second, &twin].iter().for_each(|d| d.refresh());
        systems.each_ref().map(System::badge)
    };
    first.waits(&waits(&["store"], &[1]));
    second.waits(&waits(&["store"], &[]));
    // The same document in another window: one place is the same, and one is new.
    twin.waits(&waits(&["store", "sync"], &[]));
    assert_eq!(all(), [4, 4, 4]);
    second.waits(&Waits::default());
    assert_eq!(all(), [3, 3, 3]);
    twin.close();
    first.refresh();
    assert_eq!(systems[0].badge(), 2);
    first.close();
    second.refresh();
    assert_eq!(systems[1].badge(), 0);
}

#[test]
fn the_mode_nothing_takes_the_badge_off_every_window() {
    let s = sandbox();
    let (a, b) = (plan(&s, "a.md"), plan(&s, "b.md"));
    let opened = Opened::default();
    let (one, two) = (System::default(), System::default());
    let (first, second) = (desk(&a, &one, &opened), desk(&b, &two, &opened));
    first.waits(&waits(&["store"], &[]));
    second.waits(&waits(&[], &[1]));
    assert_eq!(two.badge(), 2);
    first.set_mode(NotificationMode::Nothing).unwrap();
    second.refresh();
    assert_eq!((one.badge(), two.badge()), (0, 0));
    second.set_mode(NotificationMode::All).unwrap();
    first.refresh();
    assert_eq!((one.badge(), two.badge()), (2, 2));
}

#[test]
fn a_mode_and_a_press_of_another_window_are_heard_also_while_this_one_sets_its_badge() {
    let s = sandbox();
    let (a, b) = (plan(&s, "a.md"), plan(&s, "b.md"));
    let (system, opened) = (System::default(), Opened::default());
    let mut w = Win::open(&a, &system, &opened);
    let other = desk(&b, &system, &opened);
    other.set_mode(NotificationMode::All).unwrap();
    w.desk.refresh();
    w.look();
    assert_eq!(w.rt.state.notification_mode(), Some(NotificationMode::All));
    let id = notify(&w.desk, &system, "edit:goal");
    assert!(opened.router(&b).press(&press(&id)));
    w.desk.refresh();
    w.look();
    assert_eq!(system.asked().fronts, 1);
}

#[test]
fn a_window_that_was_killed_counts_no_more() {
    let s = sandbox();
    let doc = plan(&s, "a.md");
    let registry = Registry::of(&s.home());
    let slot = registry.enter(&doc).unwrap();
    slot.write(&doc, &waits(&["store"], &[])).unwrap();
    // Its files stay, and nobody holds the lock.
    let dir = s.home().state().join("notifications/windows");
    std::fs::copy(dir.join(format!("{}.json", slot.name())), dir.join("w9-0.json")).unwrap();
    std::fs::write(dir.join("w9-0.lock"), "").unwrap();
    let open = registry.windows();
    assert_eq!(open.len(), 1);
    assert_eq!(count(open.iter().map(|(_, w)| w), None), 1);
    assert!(!dir.join("w9-0.json").exists());
}

#[test]
fn a_window_whose_files_cannot_be_written_counts_its_own_places() {
    let s = sandbox();
    let doc = plan(&s, "a.md");
    std::fs::create_dir_all(s.home().state()).unwrap();
    // A file stands where the folder should be.
    std::fs::write(s.home().state().join("notifications"), "").unwrap();
    let system = System::default();
    let d = desk(&doc, &system, &Opened::default());
    d.waits(&waits(&["store"], &[1]));
    assert_eq!(system.badge(), 2);
    notify(&d, &system, "decision:store");
    assert_eq!(system.asked().requests.len(), 1);
}

#[test]
fn a_press_goes_to_the_window_that_sent_it() {
    let s = sandbox();
    let doc = plan(&s, "a.md");
    let other = plan(&s, "b.md");
    let (system, opened) = (System::default(), Opened::default());
    let (sender, twin, stranger) = (
        desk(&doc, &system, &opened),
        desk(&doc, &system, &opened),
        desk(&other, &system, &opened),
    );
    let id = notify(&sender, &system, "decision:store");
    // macOS may give the press to any folio that runs.
    assert!(opened.router(&other).press(&press(&id)));
    assert!(opened.all().is_empty());
    assert_eq!(stranger.pressed(), None);
    assert_eq!(twin.pressed(), None);
    assert_eq!(sender.pressed().unwrap(), ["decision:store".parse().unwrap()]);
    assert_eq!(system.asked().fronts, 1);
    assert_eq!(sender.pressed(), None, "a press leads once");
    // The sender is gone: the other window of the document has it.
    let id = notify(&sender, &system, "decision:store");
    sender.close();
    assert!(opened.router(&other).press(&press(&id)));
    assert!(twin.pressed().is_some());
    assert!(opened.all().is_empty());
}

/// Counts how many times the desk wakes its window.
fn wakes(desk: &WindowNotifications) -> Arc<AtomicUsize> {
    let count = Arc::new(AtomicUsize::new(0));
    let more = count.clone();
    desk.watch(Arc::new(move || {
        more.fetch_add(1, Ordering::SeqCst);
    }));
    count
}

#[test]
fn a_second_press_right_after_the_first_wakes_the_window_again() {
    let s = sandbox();
    let doc = plan(&s, "a.md");
    let system = System::default();
    let d = desk(&doc, &system, &Opened::default());
    let first = notify(&d, &system, "decision:store");
    let second = notify(&d, &system, "edit:goal");
    // All but the press is known before: nothing else may wake the window.
    d.look();
    let woken = wakes(&d);
    system.press(&first);
    assert!(woken.swap(0, Ordering::SeqCst) > 0);
    assert_eq!(d.pressed().unwrap(), ["decision:store".parse().unwrap()]);
    system.press(&second);
    assert!(woken.load(Ordering::SeqCst) > 0, "the second press woke nobody");
    assert_eq!(d.pressed().unwrap(), ["edit:goal".parse().unwrap()]);
    assert_eq!(d.pressed(), None, "a press leads once");
}

#[test]
fn a_look_that_finds_nothing_new_does_not_wake_the_window() {
    let s = sandbox();
    let doc = plan(&s, "a.md");
    let system = System::default();
    let d = desk(&doc, &system, &Opened::default());
    notify(&d, &system, "edit:goal");
    d.look();
    let woken = wakes(&d);
    d.look();
    d.look();
    assert_eq!(woken.load(Ordering::SeqCst), 0);
}

#[test]
fn a_press_on_a_closed_window_opens_its_document_and_leads_there() {
    let s = sandbox();
    let doc = plan(&s, "a.md");
    let (system, opened) = (System::default(), Opened::default());
    let ask = |text: &str| Kind::Ask {
        thread: None,
        block: "goal".into(),
        range: None,
        text: text.into(),
        kind: MessageKind::Question,
    };
    host::apply(&doc, Op::person(ask("Why?")), clock()).unwrap();
    let mut w = Win::open(&doc, &system, &opened);
    let answer = Kind::Answer {
        thread: ThreadId::from_number(1).unwrap(),
        to: None,
        text: "Because.".into(),
    };
    host::apply(&doc, Op::agent(answer), clock()).unwrap();
    w.read();
    w.after(2.0);
    let id = system.asked().requests[0].id.clone();
    drop(w);
    assert_eq!(system.badge(), 0);
    assert!(opened.router(&doc).press(&press(&id)));
    assert_eq!(opened.all(), [doc.to_path_buf()]);
    // The window that opens now.
    let mut w = Win::open(&doc, &system, &opened);
    w.look();
    w.after(1.0);
    w.after(1.0);
    assert_eq!(w.focused().as_deref(), Some("msg-t0001.2"));
}

#[test]
fn only_a_notification_of_folio_opens_something() {
    let s = sandbox();
    let doc = plan(&s, "a.md");
    let (system, opened) = (System::default(), Opened::default());
    let d = desk(&doc, &system, &opened);
    let id = notify(&d, &system, "edit:goal");
    d.close();
    let router = opened.router(&doc);
    for id in ["", "w1-99", "../../catalog", "a/b"] {
        assert!(!router.press(&press(id)), "{id}");
    }
    assert!(router.press(&press(&id)));
    assert!(!router.press(&press(&id)), "the second press of the same one");
    assert_eq!(opened.all().len(), 1);
}

#[test]
fn a_press_nobody_took_is_over_after_a_minute() {
    let s = sandbox();
    let doc = plan(&s, "a.md");
    let registry = Registry::of(&s.home());
    let posted = Posted {
        document: doc.to_path_buf(),
        window: "w9-0".into(),
        targets: vec!["edit:goal".into()],
        at: 0,
        token: None,
    };
    for (id, late, taken) in [("w9-0-0", 60, true), ("w9-0-1", 61, false)] {
        registry.post(id, &posted).unwrap();
        let token = Some("a token".to_owned());
        registry.press(&Press { id: id.into(), token }, 100).unwrap();
        let got = registry.take(&doc, "w1-0", 100 + late);
        assert_eq!(got.is_some(), taken);
        assert!(got.is_none_or(|p| p.token.as_deref() == Some("a token")));
    }
}

#[test]
fn the_system_gets_no_path_and_no_place_of_a_document() {
    let s = sandbox();
    let doc = plan(&s, "secret-plan.md");
    let system = System::default();
    let d = desk(&doc, &system, &Opened::default());
    notify(&d, &system, "decision:private-name");
    let asked = system.asked();
    let Request { id, group, title, body } = &asked.requests[0];
    for text in [id, group, title, body] {
        assert!(
            !text.contains('/') && !text.contains("secret") && !text.contains("private"),
            "{text}"
        );
    }
}

/// The trait has a use for a system that can do nothing.
#[test]
fn a_system_that_does_nothing_stops_nothing() {
    struct Nothing;
    impl Platform for Nothing {
        fn begin(&self, _: folio::notifications::Pressed, _: folio_ui::Notify) {}
        fn deliver(&self, _: &Request) {}
        fn badge(&self, _: usize, _: bool) {}
        fn front(&self) {}
        fn trouble(&self) -> Option<folio_ui::NotificationTrouble> {
            Some(folio_ui::NotificationTrouble::Unavailable)
        }
    }
    let s = sandbox();
    let doc = plan(&s, "a.md");
    let nobody = |_: &Path| Err(std::io::Error::other("no"));
    let d = WindowNotifications::new(&doc, Arc::new(Nothing), Arc::new(nobody), clock);
    let host = folio::window::FileHost::new(&doc).with_notifications(Arc::new(d));
    use folio_ui::Host;
    host.apply(Op::person(Kind::Edit {
        block: "goal".into(),
        base: None,
        text: "Notes stay on this computer.".into(),
    }))
    .unwrap();
    assert!(std::fs::read_to_string(&*doc).unwrap().contains("on this computer"));
}
