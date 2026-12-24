//! Who may open which document from another device (SPEC §10): `share/access.json` among folio's
//! own files, for the person alone. It has the computer's key, the documents the person shares
//! with the ids devices know them by, the open invitations and the devices with what each may
//! open. Nothing of it is in a document or a project.
//!
//! Every change is made whole under `share/access.lock`. The command line, the window and the
//! helper read the same file at each question, so a right that is gone is gone at once, whoever
//! took it away. What a device says about itself is only text to show: rights go by its key.

pub mod helper;
pub mod overview;

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::PathBuf;

use blindrelay::devices::NewDevice;
use blindrelay::keys::{KeyPair, device_id};
use blindrelay::pairing::PairingCode;
use serde::{Deserialize, Serialize};

use super::store::{own_folder, read_private, write_private};
use super::{DocFile, Home, HostError, Result, read, unknown};

/// The prefix of folio's pairing codes.
pub const PREFIX: &str = "folio1";
/// How long an invitation lives, in seconds.
pub const INVITATION: i64 = 5 * 60;

const VERSION: u32 = 1;

/// Bytes nobody should read in a log or in a message.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
struct Secret(String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn key_of(hex: &str) -> Option<[u8; 32]> {
    let digits = hex.as_bytes();
    if digits.len() != 64 || !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut out = [0; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// A new id nobody can guess.
fn new_id() -> io::Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(hex(&bytes))
}

/// A shared document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    /// What devices call it. A document shared anew gets another one.
    pub id: String,
    pub path: PathBuf,
}

/// An invitation that is open, or that a device has begun to pair with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    id: String,
    document: String,
    expires: i64,
    /// None once a device took it: it never gives it twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    secret: Option<Secret>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub document: String,
    pub at: i64,
}

/// A device that has paired once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    /// Its proved key, in hex.
    pub key: String,
    /// Its own words, only to show.
    pub name: String,
    pub kind: String,
    /// When it was let in last.
    pub admitted: i64,
    /// What it may open; none: it was here before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grants: Vec<Grant>,
}

impl Device {
    pub fn may_open(&self, document: &str) -> bool {
        self.grants.iter().any(|g| g.document == document)
    }
}

/// The file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    folio_share: u32,
    /// It grows with every change: the helper says up to which one it has followed.
    pub generation: u64,
    /// The service's address, as the person wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<Secret>,
    #[serde(default)]
    pub documents: Vec<Shared>,
    #[serde(default)]
    invitations: Vec<Kept>,
    #[serde(default)]
    pub devices: Vec<Device>,
}

impl Default for State {
    fn default() -> State {
        State {
            folio_share: VERSION,
            generation: 0,
            address: None,
            key: None,
            documents: Vec::new(),
            invitations: Vec::new(),
            devices: Vec::new(),
        }
    }
}

impl State {
    pub fn document(&self, doc: &DocFile) -> Option<&Shared> {
        self.documents.iter().find(|d| d.path == **doc)
    }

    /// The device with this key, also when it may open nothing any more.
    pub(crate) fn device(&self, key: &[u8; 32]) -> Option<&Device> {
        let key = hex(key);
        self.devices.iter().find(|d| d.key == key)
    }

    /// The computer's keys, once a document is shared.
    pub fn keys(&self) -> Option<KeyPair> {
        self.key.as_ref().and_then(|k| key_of(&k.0)).map(KeyPair::from_private)
    }

    /// The open invitations of a document: their ids and when they end.
    pub fn open_invitations(&self, document: &str, now: i64) -> Vec<(String, i64)> {
        let open = |i: &&Kept| i.document == document && i.secret.is_some() && now < i.expires;
        let all = self.invitations.iter().filter(open);
        all.map(|i| (i.id.clone(), i.expires)).collect()
    }

    fn unshare(&mut self, gone: impl Fn(&str) -> bool) {
        self.documents.retain(|d| !gone(&d.id));
        self.invitations.retain(|i| !gone(&i.document));
        for d in &mut self.devices {
            d.grants.retain(|g| !gone(&g.document));
        }
    }
}

/// An invitation as the person gets it. The code is its secret.
#[derive(Clone, PartialEq, Eq)]
pub struct Invitation {
    pub id: String,
    pub code: String,
    /// Seconds since 1970.
    pub expires: i64,
}

impl fmt::Debug for Invitation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Invitation({}, until {})", self.id, self.expires)
    }
}

/// A device's right to a document. While it is held, nobody takes the right away.
pub struct Permit {
    pub doc: DocFile,
    _held: File,
}

/// The access of one person's devices to their documents.
#[derive(Clone, Debug)]
pub struct Share {
    home: Home,
    /// The folio that is started as the helper.
    program: Option<PathBuf>,
}

/// The file with its lock.
struct Held {
    state: State,
    was: State,
    dir: PathBuf,
    _lock: File,
}

impl Held {
    /// Writes what changed, with the invitations that ended left out.
    fn save(&mut self, now: i64) -> Result<u64> {
        self.state.invitations.retain(|i| now < i.expires);
        if self.state != self.was {
            self.state.generation = self.was.generation + 1;
            let text = serde_json::to_string_pretty(&self.state).map_err(io::Error::other)?;
            write_private(&self.dir.join("access.json"), &text)?;
            self.was = self.state.clone();
        }
        Ok(self.state.generation)
    }
}

impl Share {
    /// The helper is this very program.
    pub fn of(home: &Home) -> Share {
        Share {
            home: home.clone(),
            program: std::env::current_exe().ok(),
        }
    }

    /// Another folio as the helper; `None`: none is started (a test does its work itself).
    pub fn with_program(mut self, program: Option<PathBuf>) -> Share {
        self.program = program;
        self
    }

    pub fn home(&self) -> &Home {
        &self.home
    }

    fn dir(&self) -> PathBuf {
        self.home.state().join("share")
    }

    fn lock(&self, shared: bool) -> Result<File> {
        own_folder(&self.dir())?;
        let path = self.dir().join("access.lock");
        let f = OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
        if shared {
            f.lock_shared()?
        } else {
            f.lock()?
        }
        Ok(f)
    }

    /// Who may open what now. It writes nothing: with no file, nothing is shared.
    pub fn state(&self) -> Result<State> {
        let path = self.dir().join("access.json");
        let refused = |why: String| unknown(&path, &why);
        if !self.dir().is_dir() {
            return Ok(State::default());
        }
        let Some(text) = read_private(&path).map_err(|e| refused(e.to_string()))? else {
            return Ok(State::default());
        };
        let state: State = serde_json::from_str(&text).map_err(|e| refused(e.to_string()))?;
        if state.folio_share != VERSION {
            return Err(refused(format!("its version is {}", state.folio_share)));
        }
        Ok(state)
    }

    fn hold(&self) -> Result<Held> {
        let lock = self.lock(false)?;
        let state = self.state()?;
        Ok(Held {
            was: state.clone(),
            state,
            dir: self.dir(),
            _lock: lock,
        })
    }

    /// Changes the file under its lock; gives the generation that has the change.
    fn change(&self, now: i64, f: impl FnOnce(&mut State) -> Result<()>) -> Result<u64> {
        let mut held = self.hold()?;
        f(&mut held.state)?;
        held.save(now)
    }

    /// The service the helper goes to. Codes made for another one are void.
    pub fn set_address(&self, address: &str, now: i64) -> Result<u64> {
        let address = checked(address)?;
        self.change(now, |s| {
            if s.address.as_ref() != Some(&address) {
                s.invitations.clear();
                s.address = Some(address);
            }
            Ok(())
        })
    }

    /// Lets devices be invited to `doc`; the first document starts the helper.
    pub fn enable(&self, doc: &DocFile, now: i64) -> Result<Shared> {
        read(doc)?;
        if doc.to_str().is_none() {
            return Err(HostError::Refused("only a path in UTF-8 can be shared".into()));
        }
        let mut held = self.hold()?;
        if held.state.address.is_none() {
            let words = "no service yet: `folio share address ADDRESS` says where the relay is";
            return Err(HostError::Usage(words.into()));
        }
        if held.state.keys().is_none() {
            held.state.key = Some(Secret(hex(&KeyPair::generate().private)));
        }
        let shared = match held.state.document(doc) {
            Some(d) => d.clone(),
            None => {
                let new = Shared {
                    id: new_id()?,
                    path: doc.to_path_buf(),
                };
                held.state.documents.push(new.clone());
                new
            }
        };
        held.save(now)?;
        self.start(&held)?;
        Ok(shared)
    }

    /// Ends the access of every device to `doc`, and its invitations. The last document ends the
    /// helper.
    pub fn disable(&self, doc: &DocFile, now: i64) -> Result<u64> {
        self.change(now, |s| {
            let id = s.document(doc).map(|d| d.id.clone());
            s.unshare(|d| Some(d) == id.as_deref());
            Ok(())
        })
    }

    /// The same for every document.
    pub fn disable_all(&self, now: i64) -> Result<u64> {
        self.change(now, |s| {
            s.unshare(|_| true);
            Ok(())
        })
    }

    /// A code with which one device can open `doc`, and only it.
    pub fn invite(&self, doc: &DocFile, now: i64) -> Result<Invitation> {
        let mut held = self.hold()?;
        let s = &mut held.state;
        let (Some(id), Some(address), Some(keys)) =
            (s.document(doc).map(|d| d.id.clone()), s.address.clone(), s.keys())
        else {
            let words = "the document is not shared; `folio share on FILE` lets devices in";
            return Err(HostError::Refused(words.into()));
        };
        let code = PairingCode::fresh(keys.public, &blindrelay::relay_url(&address));
        let expires = now + INVITATION;
        s.invitations.push(Kept {
            id: code.offer_id(),
            document: id,
            expires,
            secret: Some(Secret(hex(&code.secret))),
        });
        held.save(now)?;
        self.start(&held)?;
        Ok(Invitation {
            id: code.offer_id(),
            code: code.to_text(PREFIX),
            expires,
        })
    }

    /// Makes an invitation void; false when it is not open.
    pub fn cancel(&self, invitation: &str, now: i64) -> Result<bool> {
        let mut held = self.hold()?;
        let all = &mut held.state.invitations;
        let was = all.len();
        all.retain(|i| i.id != invitation);
        let found = all.len() < was;
        held.save(now)?;
        Ok(found)
    }

    /// Takes everything from a device; `None`: nobody knows it.
    pub fn revoke(&self, device: &str, now: i64) -> Result<Option<u64>> {
        let mut held = self.hold()?;
        let Some(d) = held.state.devices.iter_mut().find(|d| d.id == device) else {
            return Ok(None);
        };
        d.grants.clear();
        Ok(Some(held.save(now)?))
    }

    /// The secret of an open invitation, once.
    pub fn take(&self, invitation: &str, now: i64) -> Result<Option<[u8; 32]>> {
        let mut held = self.hold()?;
        let open = |i: &&mut Kept| i.id == invitation && now < i.expires;
        let secret = held
            .state
            .invitations
            .iter_mut()
            .find(open)
            .and_then(|i| i.secret.take());
        held.save(now)?;
        Ok(secret.and_then(|s| key_of(&s.0)))
    }

    /// Lets the device in to the document of its invitation. `None`: the invitation was cancelled
    /// or ended since the device took it, and gives nothing.
    pub fn admit(&self, new: &NewDevice, now: i64) -> Result<Option<Device>> {
        let mut held = self.hold()?;
        let s = &mut held.state;
        let begun = |i: &Kept| i.id == new.offer && i.secret.is_none() && now < i.expires;
        let Some(at) = s.invitations.iter().position(begun) else {
            return Ok(None);
        };
        let document = s.invitations.remove(at).document;
        let key = hex(&new.key);
        let at = s.devices.iter().position(|d| d.key == key).unwrap_or_else(|| {
            s.devices.push(Device {
                id: device_id(&new.key),
                key,
                name: String::new(),
                kind: String::new(),
                admitted: now,
                grants: Vec::new(),
            });
            s.devices.len() - 1
        });
        let d = &mut s.devices[at];
        (d.name, d.kind, d.admitted) = (new.name.clone(), new.kind.clone(), now);
        if !d.may_open(&document) {
            d.grants.push(Grant { document, at: now });
        }
        let device = d.clone();
        held.save(now)?;
        Ok(Some(device))
    }

    /// The device with this key, while it may open anything.
    pub fn active(&self, key: &[u8; 32]) -> Result<Option<Device>> {
        let s = self.state()?;
        Ok(s.device(key).filter(|d| !d.grants.is_empty()).cloned())
    }

    /// The right of the device with `key` to the document it calls `id`, held until dropped.
    /// `None` for every other id: whether there is such a document is not said.
    pub fn permit(&self, key: &[u8; 32], id: &str) -> Result<Option<Permit>> {
        let held = self.lock(true)?;
        let s = self.state()?;
        if !s.device(key).is_some_and(|d| d.may_open(id)) {
            return Ok(None);
        }
        let Some(shared) = s.documents.iter().find(|d| d.id == id) else {
            return Ok(None);
        };
        let doc = self.home.doc(&shared.path)?;
        // A link put in its place leads to a file the person did not share.
        Ok((*doc == *shared.path).then_some(Permit { doc, _held: held }))
    }
}

/// The address of a service: a host name, or `wss://…` (`ws://…` for a trial on this computer).
/// Nothing in it may be a secret: it is in every code and goes to the service.
fn checked(address: &str) -> Result<String> {
    let address = address.trim();
    let (scheme, host) = match address.split_once("://") {
        Some((scheme @ ("wss" | "ws"), host)) => (Some(scheme), host),
        Some(_) => (None, ""),
        None => (None, address),
    };
    let host = host.trim_end_matches(['/', ':']);
    let fits = |c: char| c.is_ascii_alphanumeric() || ".-_:/[]".contains(c);
    if host.is_empty() || host.starts_with(['/', ':']) || host.len() > 200 || !host.chars().all(fits) {
        let words = format!("{address:?} is not an address of a service: write its host name, or wss://HOST");
        return Err(HostError::Usage(words));
    }
    Ok(scheme.map_or_else(|| host.to_string(), |s| format!("{s}://{host}")))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("relay.example", Some("relay.example"))]
    #[case(" wss://relay.example/ ", Some("wss://relay.example"))]
    #[case("ws://127.0.0.1:7373", Some("ws://127.0.0.1:7373"))]
    #[case("wss://relay.example/folio", Some("wss://relay.example/folio"))]
    #[case("https://relay.example", None)]
    #[case("wss://user:word@relay.example", None)]
    #[case("wss://relay.example?key=word", None)]
    #[case("", None)]
    #[case("wss://", None)]
    fn an_address_is_a_host_and_carries_no_secret(#[case] given: &str, #[case] want: Option<&str>) {
        assert_eq!(checked(given).ok().as_deref(), want);
    }

    #[test]
    fn secrets_do_not_show_in_debug() {
        let state = State {
            key: Some(Secret("5e".repeat(32))),
            ..State::default()
        };
        assert!(!format!("{state:?}").contains("5e5e"));
        assert_eq!(key_of(&"5e".repeat(32)), Some([0x5e; 32]));
        assert_eq!(key_of("zz"), None);
    }
}
