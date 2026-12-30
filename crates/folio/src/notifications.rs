//! folio's notifications and badge (SPEC §7.1): the desk of one window ([`WindowNotifications`])
//! between `folio_ui` and the system. The mode is in a file of its own ([`preferences`]); what the
//! other windows of folio wait for, and which notification leads where, is in small files every
//! folio of this person reads ([`registry`]); how the system is asked is [`macos`]'s and
//! [`linux`]'s. Whatever does not work here is left out: nothing of it stops the window.
//!
//! No path and no words of a document go to the system but its title: a notification has a number
//! of its own, and folio's files say what it stands for.

pub mod linux;
pub mod macos;
pub mod preferences;
pub mod registry;

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use folio_ui::{
    Notification, NotificationDesk, NotificationMode, NotificationTarget, NotificationTrouble, Notify, Raise, Waits,
};

use crate::host::{self, Home};
use preferences::Preferences;
use registry::{Posted, Registry, Slot};

/// Who folio is for the system: the bundle on macOS, the desktop entry on Linux.
pub const APP_ID: &str = "io.github.bobuk.folio";

/// How often a window looks at the files of the others.
const LOOK: Duration = Duration::from_millis(300);

/// One notification as the system gets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: String,
    /// Notifications of one document stand together.
    pub group: String,
    pub title: String,
    pub body: String,
}

/// Whether the system shows folio's notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Allowed,
    /// The person was not asked yet: the first notification asks them.
    Unasked,
    Denied,
    /// There is no service, or folio is nobody it knows.
    Unavailable,
}

impl Permission {
    pub fn trouble(self) -> Option<NotificationTrouble> {
        match self {
            Permission::Allowed | Permission::Unasked => None,
            Permission::Denied => Some(NotificationTrouble::Denied),
            Permission::Unavailable => Some(NotificationTrouble::Unavailable),
        }
    }
}

/// A pressed notification: its id, and what Wayland wants to bring a window to the front.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Press {
    pub id: String,
    pub token: Option<String>,
}

/// Called with each press, on any thread.
pub type Pressed = Arc<dyn Fn(Press) + Send + Sync>;
/// Called once with the permission, on any thread, maybe at once.
pub type Tell = Box<dyn FnOnce(Permission) + Send>;

/// The system as a desk sees it. Nothing here fails: what cannot be done is not done.
pub trait Platform: Send + Sync + 'static {
    /// Presses go to `pressed` from now on; `changed` is called when the trouble is another one.
    fn begin(&self, pressed: Pressed, changed: Notify);
    fn deliver(&self, r: &Request);
    /// The number on folio's icon; 0 takes it off. On the window's thread. `again`: another folio
    /// opened or closed, and the system may have lost the number with it.
    fn badge(&self, count: usize, again: bool);
    /// After a press, on the window's thread.
    fn front(&self);
    /// What stands in the way, as it was found last; it is looked at again.
    fn trouble(&self) -> Option<NotificationTrouble>;
    fn has_settings(&self) -> bool {
        false
    }
    fn open_settings(&self) {}
}

/// The system folio runs on; `None`: folio knows no notifications there.
pub fn platform() -> Option<Arc<dyn Platform>> {
    #[cfg(target_os = "macos")]
    return Some(Arc::new(macos::Mac::new(macos::System)));
    #[cfg(target_os = "linux")]
    return Some(Arc::new(linux::Linux::new(linux::System::new())));
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    None
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn permission(p: rune_notify::Permission) -> Permission {
    match p {
        rune_notify::Permission::Allowed | rune_notify::Permission::Provisional => Permission::Allowed,
        rune_notify::Permission::NotDetermined => Permission::Unasked,
        rune_notify::Permission::Denied => Permission::Denied,
        _ => Permission::Unavailable,
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn notification(r: &Request) -> rune_notify::Notification {
    rune_notify::Notification::new(&r.id, &r.title)
        .body(&r.body)
        .group(&r.group)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn press(c: &rune_notify::Click) -> Press {
    Press {
        id: c.id.clone(),
        token: c.activation_token().map(str::to_owned),
    }
}

/// Opens the window of a document in a process of its own.
pub type Opener = Arc<dyn Fn(&Path) -> io::Result<()> + Send + Sync>;

/// What [`Router::bring`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brought {
    /// A new window opens.
    Opened,
    /// The document had its window, which was asked to come to the front.
    Open,
}

/// Leads a pressed notification to its document: the open window finds the press by itself; with
/// none open, one opens and finds it.
#[derive(Clone)]
pub struct Router {
    registry: Registry,
    open: Opener,
    clock: fn() -> i64,
}

impl Router {
    pub fn new(home: &Home, open: Opener, clock: fn() -> i64) -> Router {
        Router {
            registry: Registry::of(home),
            open,
            clock,
        }
    }

    /// Shows the window of a document: the one that is open comes to the front as after a press,
    /// and only with none open one opens. A document has one window.
    pub fn bring(&self, document: &Path) -> io::Result<Brought> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let all = self.registry.windows();
        let Some((window, w)) = all.into_iter().find(|(_, w)| w.document == document) else {
            return (self.open)(document).map(|()| Brought::Opened);
        };
        let id = format!("b{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst));
        let posted = Posted {
            document: w.document,
            window,
            targets: Vec::new(),
            at: (self.clock)(),
            token: None,
        };
        self.registry.post(&id, &posted)?;
        self.press(&Press { id, token: None });
        Ok(Brought::Open)
    }

    /// False: this notification is not folio's, or it was pressed before.
    pub fn press(&self, press: &Press) -> bool {
        let Some(p) = self.registry.press(press, (self.clock)()) else {
            return false;
        };
        let open = self.registry.windows().iter().any(|(_, w)| w.document == p.document);
        // A document that went stays away: there is nobody to tell.
        open || (self.open)(&p.document).is_ok()
    }
}

/// What the other folios and the person's choice are now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Outside {
    mode: NotificationMode,
    count: usize,
    windows: usize,
    pressed: bool,
}

struct Inner {
    document: host::DocFile,
    group: String,
    preferences: Preferences,
    router: Router,
    platform: Arc<dyn Platform>,
    /// This window among the open ones; `None`: it is closed, or folio cannot write there.
    slot: Mutex<Option<Slot>>,
    /// What waits here, also when the slot could not be written.
    mine: Mutex<Waits>,
    outside: Mutex<Outside>,
    /// The windows there were when the badge was set last.
    badged: Mutex<usize>,
    watchers: Mutex<Vec<Notify>>,
    raise: Mutex<Option<Raise>>,
    begun: AtomicBool,
    closed: AtomicBool,
    sent: AtomicU32,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The first thing of every command that opens a window: on macOS it goes on as the program in
/// folio's bundle ([`macos::bundle`]); on Linux the windows get the name of its desktop entry.
pub fn enter() {
    #[cfg(target_os = "macos")]
    if let Ok(home) = Home::from_env() {
        macos::bundle::enter(&home.state().join("app"), APP_ID);
    }
    #[cfg(target_os = "linux")]
    linux::name_windows();
}

/// How long the list waits for the press that may have started folio.
#[cfg(target_os = "macos")]
const LAUNCH: Duration = Duration::from_millis(700);

/// Runs the window with the list. macOS starts folio with no arguments for a press on a
/// notification of a window that is closed: then the document opens and the list does not.
pub fn run_list(list: crate::list_window::ListHost, options: folio_ui::Options, router: Router) {
    #[cfg(target_os = "macos")]
    if rune_notify::available() {
        let taken = Arc::new(AtomicBool::new(false));
        let mark = taken.clone();
        rune_notify::on_click(move |c| {
            let led = router.press(&press(&c));
            mark.fetch_or(led, Ordering::SeqCst);
        });
        // A folio the person started in a terminal has no press to wait for.
        if rustix::process::getppid().is_some_and(|p| p.as_raw_nonzero().get() == 1) {
            let taken = move || taken.load(Ordering::SeqCst);
            return folio_ui::run_list_unless(list, options, Vec::new(), LAUNCH, taken);
        }
        return folio_ui::run_list(list, options, Vec::new());
    }
    let _ = router;
    folio_ui::run_list(list, options, Vec::new());
}

/// The desk of one window over one document.
#[derive(Clone)]
pub struct WindowNotifications(Arc<Inner>);

impl WindowNotifications {
    /// The desk of the window that opens `document` now.
    pub fn new(document: &host::DocFile, platform: Arc<dyn Platform>, open: Opener, clock: fn() -> i64) -> Self {
        let router = Router::new(document.home(), open, clock);
        let slot = router.registry.enter(document).ok();
        WindowNotifications(Arc::new(Inner {
            group: registry::name_of(document),
            document: document.clone(),
            preferences: Preferences::of(document.home()),
            router,
            platform,
            slot: Mutex::new(slot),
            mine: Mutex::default(),
            outside: Mutex::default(),
            badged: Mutex::new(0),
            watchers: Mutex::default(),
            raise: Mutex::default(),
            begun: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            sent: AtomicU32::new(0),
        }))
    }

    /// Looks at the files of the others, and tells the window when something there is new. A window
    /// that is watched does this by itself. A press that waits is told every time: it may be another
    /// one than the last look saw, and it is over when the window takes it.
    pub fn look(&self) {
        let now = self.0.outside();
        let before = std::mem::replace(&mut *held(&self.0.outside), now);
        if now.pressed || before != now {
            self.0.tell();
        }
    }

    /// The window that is watched looks by itself until it closes.
    fn follow(&self) {
        let weak = Arc::downgrade(&self.0);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(LOOK);
                match weak.upgrade() {
                    Some(inner) if !inner.closed.load(Ordering::SeqCst) => WindowNotifications(inner).look(),
                    _ => return,
                }
            }
        });
    }
}

impl Inner {
    fn tell(&self) {
        let all = held(&self.watchers).clone();
        all.iter().for_each(|w| w());
    }

    fn name(&self) -> Option<String> {
        held(&self.slot).as_ref().map(|s| s.name().to_owned())
    }

    fn outside(&self) -> Outside {
        let mode = self.preferences.mode();
        let windows = self.router.registry.windows();
        let me = self.name();
        let others = windows
            .iter()
            .filter(|(name, _)| Some(name) != me.as_ref())
            .map(|(_, w)| w);
        let mine = (!self.closed.load(Ordering::SeqCst)).then(|| held(&self.mine).clone());
        Outside {
            mode,
            count: match mode {
                NotificationMode::Nothing => 0,
                _ => registry::count(others, mine.as_ref().map(|w| (&*self.document, w))),
            },
            windows: windows.len(),
            pressed: me.is_some_and(|me| {
                let now = (self.router.clock)();
                self.router.registry.waits_for(&self.document, &me, now)
            }),
        }
    }

    /// What is new in the files besides the number is still told by the next
    /// [`WindowNotifications::look`].
    fn badge(&self) {
        let now = self.outside();
        let before = std::mem::replace(&mut *held(&self.badged), now.windows);
        self.platform.badge(now.count, before != now.windows);
    }
}

impl NotificationDesk for WindowNotifications {
    fn mode(&self) -> NotificationMode {
        self.0.preferences.mode()
    }

    fn set_mode(&self, mode: NotificationMode) -> Result<(), String> {
        let out = self.0.preferences.keep(mode).map_err(|e| e.to_string());
        self.0.badge();
        out
    }

    fn deliver(&self, n: &Notification) {
        let i = &self.0;
        let window = i.name().unwrap_or_else(|| format!("p{}", std::process::id()));
        let id = format!("{window}-{}", i.sent.fetch_add(1, Ordering::SeqCst));
        let posted = Posted {
            document: i.document.to_path_buf(),
            window,
            targets: n.targets.iter().map(ToString::to_string).collect(),
            at: (i.router.clock)(),
            token: None,
        };
        // Without its file a press still brings folio to the front.
        let _ = i.router.registry.post(&id, &posted);
        i.platform.deliver(&Request {
            id,
            group: i.group.clone(),
            title: n.title.clone(),
            body: n.body.clone(),
        });
    }

    fn waits(&self, waits: &Waits) {
        *held(&self.0.mine) = waits.clone();
        if let Some(s) = held(&self.0.slot).as_ref() {
            let _ = s.write(&self.0.document, waits);
        }
        self.0.badge();
    }

    fn watch(&self, notify: Notify) {
        held(&self.0.watchers).push(notify);
        if self.0.begun.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = Arc::downgrade(&self.0);
        let changed: Notify = Arc::new(move || {
            if let Some(i) = weak.upgrade() {
                i.tell();
            }
        });
        let (router, weak) = (self.0.router.clone(), Arc::downgrade(&self.0));
        let pressed: Pressed = Arc::new(move |p| {
            router.press(&p);
            if let Some(i) = weak.upgrade() {
                WindowNotifications(i).look();
            }
        });
        self.0.platform.begin(pressed, changed);
        self.follow();
    }

    fn refresh(&self) {
        self.0.badge();
    }

    fn pressed(&self) -> Option<Vec<NotificationTarget>> {
        let i = &self.0;
        let me = i.name()?;
        let p = i.router.registry.take(&i.document, &me, (i.router.clock)())?;
        if let (Some(token), Some(raise)) = (p.token, held(&i.raise).clone()) {
            raise(token);
        }
        i.platform.front();
        Some(p.targets.iter().filter_map(|t| t.parse().ok()).collect())
    }

    fn raise_by(&self, raise: Raise) {
        *held(&self.0.raise) = Some(raise);
    }

    /// With a file of changes folio cannot read, nothing is known to be the agent's yet.
    fn agent_edits(&self) -> Option<BTreeMap<String, u64>> {
        Some(host::changes::edits(&self.0.document).unwrap_or_default())
    }

    fn trouble(&self) -> Option<NotificationTrouble> {
        self.0.platform.trouble()
    }

    fn has_settings(&self) -> bool {
        self.0.platform.has_settings()
    }

    fn open_settings(&self) {
        self.0.platform.open_settings();
    }

    fn close(&self) {
        if self.0.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        *held(&self.0.slot) = None;
        *held(&self.0.mine) = Waits::default();
        self.0.badge();
        held(&self.0.watchers).clear();
    }
}
