//! What the person wants to be told of: `notifications.json` in folio's own folder, apart from the
//! documents and from CM's prefs. A file that is not there or cannot be read is the default.

use std::io;
use std::path::PathBuf;

use folio_ui::NotificationMode;
use serde::{Deserialize, Serialize};

use crate::host::Home;
use crate::host::store::{own_folder, write_atomic};

/// The version of the file.
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct File {
    folio_notifications: u32,
    mode: String,
}

#[derive(Clone, Debug)]
pub struct Preferences {
    path: PathBuf,
}

impl Preferences {
    pub fn of(home: &Home) -> Preferences {
        Preferences {
            path: home.state().join("notifications.json"),
        }
    }

    pub fn mode(&self) -> NotificationMode {
        let text = std::fs::read(&self.path).unwrap_or_default();
        let file: Option<File> = serde_json::from_slice(&text).ok();
        let file = file.filter(|f| f.folio_notifications == VERSION);
        file.and_then(|f| NotificationMode::of_code(&f.mode))
            .unwrap_or_default()
    }

    pub fn keep(&self, mode: NotificationMode) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            own_folder(dir)?;
        }
        let file = File {
            folio_notifications: VERSION,
            mode: mode.code().to_owned(),
        };
        write_atomic(&self.path, serde_json::to_string_pretty(&file)?)
    }
}
