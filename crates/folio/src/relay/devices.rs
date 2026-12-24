//! The devices and invitations of [`crate::host::share`] as blindrelay asks for them. The library
//! proves the key and brings the invitation's id; which document that opens is decided there.

use blindrelay::devices::{DeviceInfo, DeviceStore, NewDevice};
use blindrelay::keys::{device_id, to32};

use super::{Relay, lock};
use crate::host::share::Device;

/// A key is 64 hex digits in the file; one that is not was refused when the file was read.
fn info(d: &Device) -> Option<DeviceInfo> {
    let digits = d.key.as_bytes().chunks(2).map(|c| {
        let c = std::str::from_utf8(c).ok()?;
        u8::from_str_radix(c, 16).ok()
    });
    Some(DeviceInfo {
        id: d.id.clone(),
        key: to32(&digits.collect::<Option<Vec<u8>>>()?)?,
        name: d.name.clone(),
        kind: d.kind.clone(),
        revoked: d.grants.is_empty(),
    })
}

impl Relay {
    fn known(&self, key: &[u8; 32]) -> Option<DeviceInfo> {
        self.share().active(key).ok().flatten().as_ref().and_then(info)
    }
}

/// Every error of the file means no: a device is let in only when the file says so.
impl DeviceStore for Relay {
    fn active(&self, key: &[u8; 32]) -> Option<DeviceInfo> {
        let mut inside = lock(&self.inner.inside);
        let known = self.known(key)?;
        inside.insert(known.id.clone());
        Some(known)
    }

    fn add(&self, new: NewDevice) -> DeviceInfo {
        let mut inside = lock(&self.inner.inside);
        // Also one that gets no right: it has a session now.
        inside.insert(device_id(&new.key));
        let admitted = self.share().admit(&new, self.now()).ok().flatten();
        if let Some(d) = admitted.as_ref().and_then(info) {
            return d;
        }
        // The library has no way to say no here. The device gets a session in which every call is
        // refused, and the helper ends it. One that has other rights keeps them and its session.
        self.known(&new.key).unwrap_or_else(|| DeviceInfo {
            id: device_id(&new.key),
            key: new.key,
            name: new.name,
            kind: new.kind,
            revoked: true,
        })
    }

    /// The library calls it to end the live sessions; the right went before, in the file.
    fn revoke(&self, id: &str) -> bool {
        self.list().iter().any(|d| d.id == id)
    }

    /// folio makes its invitations itself, each with its document ([`crate::host::share::Share::invite`]).
    /// An offer made here would open nothing, so it is not kept.
    fn put_offer(&self, _: &str, _: [u8; 32], _: u64) {}

    fn take_offer(&self, offer: &str, _: u64) -> Option<[u8; 32]> {
        self.share().take(offer, self.now()).ok().flatten()
    }

    fn list(&self) -> Vec<DeviceInfo> {
        let state = self.share().state().unwrap_or_default();
        state.devices.iter().filter_map(info).collect()
    }
}
