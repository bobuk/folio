//! Notifications and the number on the icon on Linux. A notification goes to the service of the
//! desktop (`org.freedesktop.Notifications`); the number is a signal that some docks listen to
//! (`com.canonical.Unity.LauncherEntry`: Ubuntu's dock, Dash to Dock, KDE's task bar), and nobody
//! says whether one does. The two do not depend on each other. The session bus is behind [`Bus`];
//! what folio does about its answers is [`Linux`]'s, the same on every machine.
//!
//! What stays a limit of the desktop is in docs/commands.md.

use std::sync::{Arc, Mutex};

use folio_ui::{NotificationTrouble, Notify};

use super::{APP_ID, Permission, Platform, Pressed, Request, Tell, held};

/// What folio asks of the session bus. Nothing here waits for an answer.
pub trait Bus: Send + Sync + 'static {
    /// Whether a service answers and takes notifications.
    fn permission(&self, tell: Tell);
    fn post(&self, r: &Request);
    /// Presses come only while this process lives.
    fn on_press(&self, f: Pressed);
    fn signal(&self, l: Launcher);
}

/// The signal for the docks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launcher {
    /// Of folio's desktop entry: `application://….desktop`.
    pub app: String,
    pub count: i64,
    pub visible: bool,
}

impl Launcher {
    pub const INTERFACE: &str = "com.canonical.Unity.LauncherEntry";
    pub const PATH: &str = "/com/canonical/unity/launcherentry/folio";

    pub fn of(count: usize) -> Launcher {
        Launcher {
            app: format!("application://{APP_ID}.desktop"),
            count: i64::try_from(count).unwrap_or(i64::MAX),
            visible: count > 0,
        }
    }
}

struct State {
    permission: Permission,
    changed: Option<Notify>,
}

pub struct Linux<B> {
    bus: Arc<B>,
    state: Arc<Mutex<State>>,
    shown: Mutex<Option<usize>>,
}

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

impl<B: Bus> Linux<B> {
    pub fn new(bus: B) -> Linux<B> {
        Linux {
            bus: Arc::new(bus),
            state: Arc::new(Mutex::new(State {
                permission: Permission::Unasked,
                changed: None,
            })),
            shown: Mutex::new(None),
        }
    }

    fn ask(&self) {
        let state = self.state.clone();
        self.bus.permission(Box::new(move |p| learn(&state, p)));
    }
}

impl<B: Bus> Platform for Linux<B> {
    fn begin(&self, pressed: Pressed, changed: Notify) {
        held(&self.state).changed = Some(changed);
        self.bus.on_press(pressed);
        self.ask();
    }

    fn deliver(&self, r: &Request) {
        let (state, bus, r) = (self.state.clone(), self.bus.clone(), r.clone());
        self.bus.permission(Box::new(move |p| {
            learn(&state, p);
            if p.trouble().is_none() {
                bus.post(&r);
            }
        }));
    }

    /// Every window says the number of all, so docks that keep one number for an app have the right
    /// one whoever spoke last. A folio that ends takes its number with it: the others say it again.
    fn badge(&self, count: usize, again: bool) {
        let mut shown = held(&self.shown);
        let same = shown.unwrap_or(0) == count;
        if same && (!again || count == 0) {
            return;
        }
        *shown = Some(count);
        self.bus.signal(Launcher::of(count));
    }

    /// The window asks for that itself: X11 lets it, Wayland with the token of the press.
    fn front(&self) {}

    fn trouble(&self) -> Option<NotificationTrouble> {
        let trouble = held(&self.state).permission.trouble();
        self.ask();
        trouble
    }
}

/// The windows opened after this belong to folio's desktop entry: its icon and its number.
#[cfg(target_os = "linux")]
pub fn name_windows() {
    rune::set_app_id(APP_ID);
}

/// The session bus of this computer.
#[cfg(target_os = "linux")]
pub struct System {
    /// To the thread that keeps the connection; `None`: it could not start.
    docks: Option<std::sync::mpsc::Sender<Launcher>>,
}

#[cfg(target_os = "linux")]
impl System {
    pub fn new() -> System {
        // The name the notifications carry, and the entry their icon is in.
        let _ = rune_notify::register(&rune_notify::Identity::new(APP_ID, "folio"));
        rune_notify::prepare();
        let (docks, says) = std::sync::mpsc::channel::<Launcher>();
        // The connection lives as long as folio: a dock forgets the number of a gone one.
        let worker = std::thread::Builder::new().name("folio-badge".into());
        let worker = worker.spawn(move || {
            let mut bus = None;
            for l in says {
                if bus.as_ref().is_none_or(rune_dbus::Connection::is_closed) {
                    bus = rune_dbus::Connection::session_timeout(std::time::Duration::from_secs(2)).ok();
                }
                if let Some(bus) = &bus {
                    let _ = emit(bus, &l);
                }
            }
        });
        System {
            docks: worker.is_ok().then_some(docks),
        }
    }
}

#[cfg(target_os = "linux")]
impl Default for System {
    fn default() -> System {
        System::new()
    }
}

/// Sends the signal for the docks on `bus`.
#[cfg(target_os = "linux")]
pub fn emit(bus: &rune_dbus::Connection, l: &Launcher) -> Result<(), String> {
    let props: std::collections::HashMap<&str, rune_dbus::Value> = [
        ("count", rune_dbus::Value::from(l.count)),
        ("count-visible", rune_dbus::Value::from(l.visible)),
    ]
    .into();
    let args = (l.app.clone(), props);
    bus.emit_signal(None, Launcher::PATH, Launcher::INTERFACE, "Update", &args)
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
impl Bus for System {
    fn permission(&self, tell: Tell) {
        rune_notify::permission(move |p| tell(super::permission(p)));
    }

    fn post(&self, r: &Request) {
        rune_notify::post(&super::notification(r));
    }

    fn on_press(&self, f: Pressed) {
        rune_notify::on_click(move |c| f(super::press(&c)));
    }

    fn signal(&self, l: Launcher) {
        if let Some(docks) = &self.docks {
            let _ = docks.send(l);
        }
    }
}
