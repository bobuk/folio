//! The example `background_notification` does what it says, over a fake system.

use folio::host;
use folio_core::{Kind, Op};
use folio_ui::{NotificationDesk, NotificationMode};

use crate::fake::{Opened, System, Win};

#[path = "../../examples/background_notification.rs"]
#[allow(dead_code)]
mod background_notification;
use background_notification::{BADGE, TARGET, agent, prepare};

#[test]
fn the_example_gives_one_notification_that_leads_to_its_place_and_the_badge_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let file = prepare(dir.path()).unwrap();
    let (system, opened) = (System::default(), Opened::default());
    let mut w = Win::open(&file, &system, &opened);
    assert_eq!(system.badge(), BADGE[0]);
    agent(&file).unwrap();
    w.read();
    assert!(system.asked().requests.is_empty(), "it waits for more");
    w.after(2.0);
    w.after(4.0);
    let requests = system.asked().requests.clone();
    let [r] = &requests[..] else { panic!("{requests:?}") };
    assert_eq!(r.title, "Reading club");
    assert_eq!(r.body, "Waiting decisions: 1 · New answers: 1");
    assert_eq!(system.badge(), BADGE[1]);

    let block = TARGET.replace(':', "-");
    assert!(!w.shows(&block));
    system.press(&r.id);
    w.look();
    w.after(2.0);
    w.after(2.0);
    assert_eq!(w.focused(), Some(block.clone()));
    assert!(w.shows(&block));
    assert_eq!(system.asked().fronts, 1);
    assert!(opened.all().is_empty(), "the window was open");
}

#[test]
fn every_choice_in_the_example_takes_one_from_the_badge() {
    let dir = tempfile::tempdir().unwrap();
    let file = prepare(dir.path()).unwrap();
    let (system, opened) = (System::default(), Opened::default());
    agent(&file).unwrap();
    let mut w = Win::open(&file, &system, &opened);
    assert_eq!(system.badge(), 3);
    w.rt.update(|s, _| s.pick("reminder", 0));
    w.look();
    assert_eq!(system.badge(), 2);
    let thread = file_thread(&file);
    host::apply(&file, Op::person(Kind::CloseThread { thread }), host::now()).unwrap();
    w.read();
    assert_eq!(system.badge(), 1);
    w.desk.set_mode(NotificationMode::Nothing).unwrap();
    assert_eq!(system.badge(), 0);
}

fn file_thread(file: &host::DocFile) -> folio_core::ThreadId {
    host::load(file).unwrap().document().threads[0].id.clone()
}
