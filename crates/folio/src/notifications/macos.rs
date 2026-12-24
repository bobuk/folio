//! Notifications and the Dock badge on macOS. The system knows an app only by its bundle, and
//! folio is one file, so [`bundle`] keeps a small `folio.app` for it. The calls of the system are
//! behind [`Center`]; what folio does about their answers is [`Mac`]'s, the same on every machine.

pub mod bundle;

use std::sync::{Arc, Mutex};

use folio_ui::{NotificationTrouble, Notify};

use super::{Permission, Platform, Pressed, Request, Tell, held};

/// What folio asks of macOS. An answer may come on any thread; nothing waits for one.
pub trait Center: Clone + Send + Sync + 'static {
    /// Whether folio may notify now. It asks the person nothing.
    fn permission(&self, tell: Tell);
    /// Shows it; the first one ever asks the person for the permission.
    fn post(&self, r: &Request);
    fn on_press(&self, f: Pressed);
    /// The number in the Dock, or none; on the main thread.
    fn badge(&self, count: Option<u32>) -> Result<(), String>;
    /// Brings folio's window to the front, out of the Dock too; on the main thread.
    fn front(&self);
    fn open_settings(&self);
}

struct State {
    permission: Permission,
    changed: Option<Notify>,
}

pub struct Mac<C> {
    center: C,
    state: Arc<Mutex<State>>,
    /// The number the Dock has.
    shown: Mutex<Option<usize>>,
}

/// Keeps the answer, and says so when it is another one.
fn learn(state: &Mutex<State>, now: Permission) {
    let mut s = held(state);
    if std::mem::replace(&mut s.permission, now).trouble() == now.trouble() {
        return;
    }
    let changed = s.changed.clone();
    drop(s);
    if let Some(changed) = changed {
        changed();
    }
}

impl<C: Center> Mac<C> {
    pub fn new(center: C) -> Mac<C> {
        Mac {
            center,
            state: Arc::new(Mutex::new(State {
                permission: Permission::Unasked,
                changed: None,
            })),
            shown: Mutex::new(None),
        }
    }

    fn ask(&self) {
        let state = self.state.clone();
        self.center.permission(Box::new(move |p| learn(&state, p)));
    }
}

impl<C: Center> Platform for Mac<C> {
    fn begin(&self, pressed: Pressed, changed: Notify) {
        held(&self.state).changed = Some(changed);
        self.center.on_press(pressed);
        self.ask();
    }

    fn deliver(&self, r: &Request) {
        let (state, center, r) = (self.state.clone(), self.center.clone(), r.clone());
        self.center.permission(Box::new(move |p| {
            learn(&state, p);
            if p.trouble().is_none() {
                center.post(&r);
            }
        }));
    }

    fn badge(&self, count: usize, _: bool) {
        let mut shown = held(&self.shown);
        // The Dock shows nothing at first: a zero is no news then.
        if shown.unwrap_or(0) == count {
            return;
        }
        let n = u32::try_from(count).unwrap_or(u32::MAX);
        // A Dock that takes no number has no say in the notifications.
        if self.center.badge((n > 0).then_some(n)).is_ok() {
            *shown = Some(count);
        }
    }

    fn front(&self) {
        self.center.front();
    }

    fn trouble(&self) -> Option<NotificationTrouble> {
        let trouble = held(&self.state).permission.trouble();
        self.ask();
        trouble
    }

    fn has_settings(&self) -> bool {
        true
    }

    fn open_settings(&self) {
        self.center.open_settings();
    }
}

/// macOS itself. Out of a bundle it says [`Permission::Unavailable`] and is asked nothing.
#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug)]
pub struct System;

#[cfg(target_os = "macos")]
impl Center for System {
    fn permission(&self, tell: Tell) {
        rune_notify::permission(move |p| tell(super::permission(p)));
    }

    fn post(&self, r: &Request) {
        rune_notify::post(&super::notification(r));
    }

    fn on_press(&self, f: Pressed) {
        rune_notify::on_click(move |c| f(super::press(&c)));
    }

    fn badge(&self, count: Option<u32>) -> Result<(), String> {
        rune::taskbar::set_app_badge(count).map_err(|e| e.to_string())
    }

    fn front(&self) {
        rune_notify::bring_to_front();
    }

    fn open_settings(&self) {
        // It hands the page over to another program, and the window does not wait for that.
        std::thread::spawn(|| {
            let _ = rune_notify::open_settings();
        });
    }
}
