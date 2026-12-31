//! Access from the person's other devices (SPEC §10): a button in the window's bar and a panel
//! over the line of the agent. Only a host that has a [`ShareDesk`] has them ([`crate::Host::sharing`]).
//!
//! The window shows what the desk says and asks it to change that; who may open what is the
//! host's. The code of an invitation is a secret: it is on the page only until it is used, ends or
//! the panel closes, and in no label or message.

mod panel;

use std::sync::Arc;

use rune::{Pixels, TextEdit, Tx};

use crate::win::Window;

pub(crate) use panel::{button, panel};

/// The process that keeps the connection, with its connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Helper {
    #[default]
    Stopped,
    Starting,
    /// It goes to the service for the first time.
    Connecting,
    Connected,
    /// The connection broke; it tries again by itself.
    Lost,
}

/// A device that was let in once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    /// Its own words about itself.
    pub name: String,
    pub kind: String,
    pub connected: bool,
    /// It may open this document.
    pub here: bool,
    /// How many documents it may open.
    pub documents: usize,
}

/// An invitation to this document that is open. Its code is not here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invited {
    pub id: String,
    /// Seconds since the epoch.
    pub expires: i64,
}

/// The sharing as it is now, for every document of the person.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sharing {
    /// The service, as the person wrote it.
    pub address: Option<String>,
    pub helper: Helper,
    /// Why the helper cannot do its work, in its own words.
    pub problem: Option<String>,
    /// Devices may be let in to this document.
    pub on: bool,
    pub invited: Vec<Invited>,
    pub devices: Vec<Device>,
    /// The other shared documents, by a name to show.
    pub others: Vec<String>,
}

/// A new invitation with its secret.
#[derive(Clone, PartialEq, Eq)]
pub struct Invitation {
    pub id: String,
    /// The whole code, to copy.
    pub code: String,
    /// The same as a QR code: rows of modules, true where dark, with no frame.
    pub qr: Vec<Vec<bool>>,
    pub expires: i64,
}

impl std::fmt::Debug for Invitation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Invitation({}, until {})", self.id, self.expires)
    }
}

/// What the person changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShareAct {
    Address(String),
    /// Devices may be let in to this document.
    On,
    /// This document ends the access of all.
    Off,
    /// Every document does.
    OffAll,
    /// An open invitation, by its id.
    Cancel(String),
    /// Everything a device may open, by its id.
    Revoke(String),
    /// All access and then the helper.
    Stop,
}

/// Why the desk did not do it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShareError {
    /// There is no service yet.
    NoAddress,
    /// These words are no address of one.
    BadAddress,
    /// In the host's own words.
    Other(String),
}

/// The host's side. Every call returns at once; the window asks again each second while its panel
/// is open, since the command line and the devices change the same things.
pub trait ShareDesk: Send + Sync + 'static {
    fn state(&self) -> Result<Sharing, String>;
    fn act(&self, act: &ShareAct) -> Result<(), ShareError>;
    /// Makes a code for one device and this document.
    fn invite(&self) -> Result<Invitation, ShareError>;
}

/// The panel in the window.
pub(crate) struct Share {
    desk: Arc<dyn ShareDesk>,
    pub(crate) open: bool,
    view: Result<Sharing, String>,
    /// The address while it is written.
    address: Option<TextEdit>,
    shown: Option<(Invitation, Pixels)>,
    copied: bool,
    error: Option<ShareError>,
}

/// Pixels of the picture for one module, and the light frame a reader needs, in modules.
const MODULE: usize = 4;
const QUIET: usize = 4;

/// Black on white in every theme: a reader needs that.
fn picture(qr: &[Vec<bool>]) -> Pixels {
    let side = (qr.len() + 2 * QUIET) * MODULE;
    let dark = |v: usize| (v / MODULE).checked_sub(QUIET);
    let mut rgba = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        let row = dark(y).and_then(|y| qr.get(y));
        for x in 0..side {
            let on = row.zip(dark(x)).and_then(|(r, x)| r.get(x)).copied().unwrap_or(false);
            let c = if on { 0 } else { 255 };
            rgba.extend([c, c, c, 255]);
        }
    }
    Pixels::from_rgba(side as u32, side as u32, rgba)
}

impl Share {
    pub fn of(desk: Arc<dyn ShareDesk>) -> Share {
        Share {
            view: desk.state(),
            desk,
            open: false,
            address: None,
            shown: None,
            copied: false,
            error: None,
        }
    }

    /// Reads the state again; true when the page must be drawn anew.
    fn read(&mut self, now: i64) -> bool {
        let new = self.desk.state();
        let open = |i: &Invitation| {
            let there = |s: &Sharing| s.invited.iter().any(|x| x.id == i.id);
            now < i.expires && new.as_ref().is_ok_and(there)
        };
        let over = self.shown.as_ref().is_some_and(|(i, _)| !open(i));
        if over {
            self.forget();
        }
        let changed = over || new != self.view;
        self.view = new;
        changed
    }

    /// The code goes from the page.
    fn forget(&mut self) {
        (self.shown, self.copied) = (None, false);
    }
}

impl Window {
    /// The panel is on the page.
    pub fn share_open(&self) -> bool {
        self.share.as_ref().is_some_and(|s| s.open)
    }

    pub fn toggle_share(&mut self) {
        let now = self.now;
        if let Some(s) = &mut self.share {
            s.open = !s.open;
            s.read(now);
            s.forget();
            (s.address, s.error) = (None, None);
        }
    }

    /// Closes the panel; false when it is not open.
    pub(crate) fn close_share(&mut self) -> bool {
        let open = self.share_open();
        if open {
            self.toggle_share();
        }
        open
    }

    /// Follows what others change. True when something did.
    pub(crate) fn poll_share(&mut self, ticked: bool, tx: &mut Tx) -> bool {
        let now = self.now;
        if self.share.as_ref().is_some_and(|s| s.open) {
            self.tick_in(1.0, tx);
        }
        let Some(s) = self.share.as_mut().filter(|s| s.open) else {
            return false;
        };
        // The minutes of an open code go too.
        ticked && (s.read(now) || s.view.as_ref().is_ok_and(|v| !v.invited.is_empty()))
    }

    pub(crate) fn share_act(&mut self, act: &ShareAct) {
        let now = self.now;
        if let Some(s) = &mut self.share {
            s.error = s.desk.act(act).err();
            if s.error.is_none() {
                s.address = None;
            }
            s.read(now);
        }
    }

    /// Asks for a code and shows it in place of the one before, which stays good.
    pub fn invite_device(&mut self) {
        let now = self.now;
        if let Some(s) = &mut self.share {
            s.forget();
            match s.desk.invite() {
                Ok(i) => {
                    let picture = picture(&i.qr);
                    (s.shown, s.error) = (Some((i, picture)), None);
                }
                Err(e) => s.error = Some(e),
            }
            s.read(now);
        }
    }

    fn copy_code(&mut self, tx: &mut Tx) {
        let code = self.share.as_ref().and_then(|s| Some(s.shown.as_ref()?.0.code.clone()));
        if let Some(code) = code {
            tx.copy_then(code, |s: &mut Window, done, _| {
                if let Some(s) = &mut s.share {
                    s.copied = done.is_ok();
                }
            });
        }
    }

    fn write_address(&mut self) {
        if let Some(s) = &mut self.share {
            let now = s.view.as_ref().ok().and_then(|v| v.address.clone());
            s.address = Some(TextEdit::new(now.unwrap_or_default()));
        }
    }

    fn address_field(&mut self) -> &mut TextEdit {
        match self.share.as_mut() {
            Some(s) => s.address.get_or_insert_with(|| TextEdit::new("")),
            None => &mut self.scratch,
        }
    }

    fn save_address(&mut self) {
        let typed = self.share.as_ref().and_then(|s| s.address.as_ref());
        let words = typed.map(|e| e.text.trim().to_owned()).unwrap_or_default();
        if !words.is_empty() {
            self.share_act(&ShareAct::Address(words));
        }
    }
}
