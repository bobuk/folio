//! What folio does about the answers of macOS and of Linux, over fake ones.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use folio::notifications::linux::{Bus, Launcher, Linux};
use folio::notifications::macos::{Center, Mac};
use folio::notifications::{Permission, Platform, Press, Pressed, Request, Tell};
use folio_ui::NotificationTrouble;
use rstest::rstest;

use crate::fake::press;

/// Both systems, as a test sees them.
#[derive(Default)]
struct Made {
    permission: Mutex<Option<Permission>>,
    posts: Mutex<Vec<String>>,
    badges: Mutex<Vec<Option<u32>>>,
    signals: Mutex<Vec<Launcher>>,
    pressed: Mutex<Option<Pressed>>,
    no_badge: bool,
    fronts: AtomicUsize,
    settings: AtomicUsize,
}

#[derive(Clone)]
struct Fake(Arc<Made>);

impl Fake {
    fn new(permission: Permission, no_badge: bool) -> Fake {
        Fake(Arc::new(Made {
            permission: Mutex::new(Some(permission)),
            no_badge,
            ..Made::default()
        }))
    }

    fn posts(&self) -> Vec<String> {
        self.0.posts.lock().unwrap().clone()
    }
}

impl Center for Fake {
    fn permission(&self, tell: Tell) {
        let p = self.0.permission.lock().unwrap().unwrap();
        tell(p);
    }
    fn post(&self, r: &Request) {
        self.0.posts.lock().unwrap().push(r.id.clone());
    }
    fn on_press(&self, f: Pressed) {
        *self.0.pressed.lock().unwrap() = Some(f);
    }
    fn badge(&self, count: Option<u32>) -> Result<(), String> {
        self.0.badges.lock().unwrap().push(count);
        if self.0.no_badge {
            Err("unsupported".into())
        } else {
            Ok(())
        }
    }
    fn front(&self) {
        self.0.fronts.fetch_add(1, Ordering::SeqCst);
    }
    fn open_settings(&self) {
        self.0.settings.fetch_add(1, Ordering::SeqCst);
    }
}

impl Bus for Fake {
    fn permission(&self, tell: Tell) {
        Center::permission(self, tell);
    }
    fn post(&self, r: &Request) {
        Center::post(self, r);
    }
    fn on_press(&self, f: Pressed) {
        Center::on_press(self, f);
    }
    fn signal(&self, l: Launcher) {
        self.0.signals.lock().unwrap().push(l);
    }
}

fn request(id: &str) -> Request {
    Request {
        id: id.into(),
        group: "plan".into(),
        title: "Notes".into(),
        body: "New answers: 1".into(),
    }
}

fn both(fake: &Fake) -> [Box<dyn Platform>; 2] {
    [Box::new(Mac::new(fake.clone())), Box::new(Linux::new(fake.clone()))]
}

#[rstest]
#[case::allowed(Permission::Allowed, None, 1)]
#[case::not_asked_yet(Permission::Unasked, None, 1)]
#[case::denied(Permission::Denied, Some(NotificationTrouble::Denied), 0)]
#[case::no_service(Permission::Unavailable, Some(NotificationTrouble::Unavailable), 0)]
fn a_notification_goes_out_only_where_the_system_takes_it(
    #[case] permission: Permission,
    #[case] trouble: Option<NotificationTrouble>,
    #[case] posts: usize,
) {
    for i in 0..2 {
        let fake = Fake::new(permission, false);
        let p = &both(&fake)[i];
        let changes = Arc::new(AtomicUsize::new(0));
        let n = changes.clone();
        p.begin(
            Arc::new(|_| {}),
            Arc::new(move || {
                n.fetch_add(1, Ordering::SeqCst);
            }),
        );
        p.deliver(&request("w1-0"));
        assert_eq!(fake.posts().len(), posts);
        assert_eq!(p.trouble(), trouble);
        // The window hears of a trouble once, not at each notification.
        assert_eq!(changes.load(Ordering::SeqCst), usize::from(trouble.is_some()));
    }
}

#[test]
fn a_permission_given_later_works_without_a_new_window() {
    for i in 0..2 {
        let fake = Fake::new(Permission::Denied, false);
        let p = &both(&fake)[i];
        p.begin(Arc::new(|_| {}), Arc::new(|| {}));
        p.deliver(&request("w1-0"));
        *fake.0.permission.lock().unwrap() = Some(Permission::Allowed);
        p.deliver(&request("w1-1"));
        assert_eq!(fake.posts(), ["w1-1"]);
        assert_eq!(p.trouble(), None);
    }
}

#[test]
fn a_press_comes_through_with_its_id() {
    for i in 0..2 {
        let fake = Fake::new(Permission::Allowed, false);
        let got: Arc<Mutex<Vec<Press>>> = Arc::default();
        let to = got.clone();
        both(&fake)[i].begin(Arc::new(move |p| to.lock().unwrap().push(p)), Arc::new(|| {}));
        let pressed = fake.0.pressed.lock().unwrap().clone().unwrap();
        pressed(press("w1-0"));
        assert_eq!(*got.lock().unwrap(), [press("w1-0")]);
    }
}

#[test]
fn the_dock_gets_a_number_when_it_changes_and_none_for_zero() {
    let fake = Fake::new(Permission::Denied, false);
    let mac = Mac::new(fake.clone());
    for n in [0, 2, 2, 3, 0, 0] {
        mac.badge(n, false);
    }
    // The badge does not ask for the permission of the notifications.
    assert_eq!(*fake.0.badges.lock().unwrap(), [Some(2), Some(3), None]);
}

#[test]
fn a_dock_that_takes_no_number_does_not_stop_the_notifications() {
    let fake = Fake::new(Permission::Allowed, true);
    let mac = Mac::new(fake.clone());
    mac.badge(2, false);
    mac.deliver(&request("w1-0"));
    assert_eq!(fake.posts(), ["w1-0"]);
    assert_eq!(mac.trouble(), None);
    // The next change tries again.
    mac.badge(2, false);
    assert_eq!(fake.0.badges.lock().unwrap().len(), 2);
}

#[test]
fn the_docks_of_linux_get_the_number_also_with_no_notification_service() {
    let fake = Fake::new(Permission::Unavailable, false);
    let linux = Linux::new(fake.clone());
    for (n, again) in [(0, false), (2, false), (2, false), (2, true), (0, false), (0, true)] {
        linux.badge(n, again);
    }
    let signals = fake.0.signals.lock().unwrap();
    let said: Vec<(i64, bool)> = signals.iter().map(|l| (l.count, l.visible)).collect();
    // Once more after another folio went: its end may have taken the number away.
    assert_eq!(said, [(2, true), (2, true), (0, false)]);
    assert_eq!(signals[0].app, "application://io.github.bobuk.folio.desktop");
}

#[test]
fn macos_has_settings_and_a_front_and_linux_leaves_both_to_the_desktop() {
    let fake = Fake::new(Permission::Denied, false);
    let [mac, linux] = both(&fake);
    for p in [&mac, &linux] {
        p.front();
        p.open_settings();
    }
    assert!(mac.has_settings() && !linux.has_settings());
    assert_eq!(fake.0.fronts.load(Ordering::SeqCst), 1);
    assert_eq!(fake.0.settings.load(Ordering::SeqCst), 1);
}
