//! The window's sharing controls over the same files the command line uses
//! ([`crate::host::share`]).

use folio_ui::{Device, Helper, Invitation, Invited, ShareAct, ShareDesk, ShareError, Sharing};

use crate::host::share::Share;
use crate::host::share::helper::PATIENCE;
use crate::host::share::overview::Running;
use crate::host::{DocFile, HostError, now};
use crate::relay::qr;

pub struct FileSharing {
    share: Share,
    file: DocFile,
}

impl FileSharing {
    pub fn new(share: Share, file: &DocFile) -> FileSharing {
        FileSharing {
            share,
            file: file.clone(),
        }
    }
}

fn failed(e: HostError) -> ShareError {
    ShareError::Other(e.to_string())
}

impl ShareDesk for FileSharing {
    fn state(&self) -> Result<Sharing, String> {
        let o = self.share.overview(now()).map_err(|e| e.to_string())?;
        let here = o.documents.iter().find(|d| *d.path == *self.file);
        let others = o.documents.iter().filter(|d| *d.path != *self.file);
        let name = |p: &std::path::Path| p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned();
        let invited = here.iter().flat_map(|d| &d.invitations).map(|i| Invited {
            id: i.id.clone(),
            expires: i.expires,
        });
        let devices = o.devices.iter().map(|d| Device {
            id: d.id.clone(),
            name: d.name.clone(),
            kind: d.kind.clone(),
            connected: d.connected,
            here: here.is_some_and(|h| h.devices.contains(&d.id)),
            documents: d.documents.len(),
        });
        Ok(Sharing {
            address: o.address.clone(),
            helper: match o.helper {
                Running::Stopped => Helper::Stopped,
                Running::Starting => Helper::Starting,
                Running::Connecting => Helper::Connecting,
                Running::Connected => Helper::Connected,
                Running::Lost => Helper::Lost,
            },
            problem: o.problem.clone(),
            on: here.is_some(),
            invited: invited.collect(),
            devices: devices.collect(),
            others: others.map(|d| name(&d.path)).collect(),
        })
    }

    fn act(&self, act: &ShareAct) -> Result<(), ShareError> {
        let (share, file, now) = (&self.share, &self.file, now());
        match act {
            ShareAct::Address(a) => match share.set_address(a, now) {
                Err(HostError::Usage(_)) => Err(ShareError::BadAddress),
                other => other.map(drop).map_err(failed),
            },
            ShareAct::On => match share.enable(file, now) {
                Err(HostError::Usage(_)) => Err(ShareError::NoAddress),
                other => other.map(drop).map_err(failed),
            },
            ShareAct::Off => share.disable(file, now).map(drop).map_err(failed),
            ShareAct::OffAll => share.disable_all(now).map(drop).map_err(failed),
            ShareAct::Cancel(id) => share.cancel(id, now).map(drop).map_err(failed),
            ShareAct::Revoke(id) => share.revoke(id, now).map(drop).map_err(failed),
            ShareAct::Stop => {
                share.disable_all(now).map_err(failed)?;
                // The access is off; the end of the process may take a moment.
                let share = share.clone();
                std::thread::spawn(move || share.stop(now, PATIENCE));
                Ok(())
            }
        }
    }

    fn invite(&self) -> Result<Invitation, ShareError> {
        let i = self.share.invite(&self.file, now()).map_err(failed)?;
        Ok(Invitation {
            qr: qr::modules(&i.code).unwrap_or_default(),
            id: i.id,
            code: i.code,
            expires: i.expires,
        })
    }
}
