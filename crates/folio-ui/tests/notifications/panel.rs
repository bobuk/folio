//! The modes in the window, and a host that has no notifications.

use folio_core::Policy;
use folio_ui::{MemoryHost, NotificationMode, NotificationTrouble};
use rstest::rstest;

use crate::common::{WIDE, clock, open};
use crate::desk::{Away, plan};

use NotificationMode::{All, Needed, Nothing};

#[rstest]
fn the_person_chooses_a_mode_and_the_host_keeps_it(#[values(All, Nothing)] mode: NotificationMode) {
    let mut w = Away::of(Needed);
    assert!(!w.has("notify-panel"));
    w.click("notify");
    w.click(&format!("notify-{}", mode.code()));
    assert_eq!(w.desk.said().mode, mode);
    assert_eq!(w.rt.state.notification_mode(), Some(mode));
    w.click("notify-close");
    assert!(!w.has("notify-panel"));
}

#[test]
fn a_mode_the_host_cannot_keep_stays_as_it_was_and_says_why() {
    let mut w = Away::of(Needed);
    w.desk.said().kept = false;
    w.click("notify");
    w.click("notify-all");
    assert_eq!(w.rt.state.notification_mode(), Some(Needed));
    assert!(w.has("notify-error"));
}

#[test]
fn a_denied_permission_leads_to_the_settings_of_the_system() {
    let mut w = Away::of(Needed);
    w.click("notify");
    assert!(!w.has("notify-denied"));
    w.desk.change(|s| s.trouble = Some(NotificationTrouble::Denied));
    w.after(1.0);
    assert!(w.has("notify-denied"));
    w.click("notify-settings");
    assert_eq!(w.desk.said().settings, 1);
    w.desk.change(|s| s.trouble = Some(NotificationTrouble::Unavailable));
    w.after(1.0);
    assert!(w.has("notify-unavailable") && !w.has("notify-settings"));
}

/// A host that was written before the notifications: it does not name them.
struct Older(MemoryHost);

impl folio_ui::Host for Older {
    fn snapshot(&self) -> folio_ui::Snapshot {
        self.0.snapshot()
    }
    fn apply(&self, op: folio_core::Op) -> Result<folio_core::Changes, folio_core::Error> {
        self.0.apply(op)
    }
    fn watch(&self, notify: folio_ui::Notify) {
        self.0.watch(notify);
    }
}

#[test]
fn a_host_without_notifications_looks_and_works_as_before() {
    let pixels = |w: &mut crate::common::Win| w.rt.capture_subtree_pixels("bar").unwrap().rgba().to_vec();
    let keys = |w: &crate::common::Win| {
        w.rt.elements()
            .into_iter()
            .map(|e| (e.path, e.rect))
            .collect::<Vec<_>>()
    };
    let host = || MemoryHost::new(plan(), Policy::standalone());
    let mut plain = open(host(), None, WIDE);
    let inner = host();
    let mut older = crate::common::open_host(Older(inner.clone()), inner, WIDE);
    assert_eq!(keys(&plain), keys(&older));
    assert_eq!(pixels(&mut plain), pixels(&mut older));
    assert!(!plain.has("notify"));
    assert_eq!(plain.rt.state.notification_mode(), None);
    // The bar of a host with the ways through the document has the same buttons as ever.
    let nav = open(host().with_navigation(), None, WIDE);
    let bar = nav.rt.elements().into_iter().filter(|e| e.path.contains("/bar/"));
    let mut in_bar: Vec<String> = bar.filter_map(|e| e.key).collect();
    in_bar.retain(|k| k.starts_with("nav-") || k.starts_with("notify"));
    assert_eq!(in_bar, ["nav-outline", "nav-search", "nav-help"]);
    assert_eq!(clock(), 1_000_000);
}
