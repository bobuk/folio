//! The one helper of a person: which process it is, how it is started and ended, and what it says
//! about itself. What it does is in [`crate::relay`].
//!
//! It holds `share/helper.lock` for as long as it lives, from before it runs: whoever starts it
//! hands the lock over as its input. Starting and leaving are both decided under the lock of the
//! access file, so there is never a second one, and none leaves while a document is shared.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{Held, Share};
use crate::host::store::{read_private, write_private};
use crate::host::{HostError, Result};

/// How long a command waits for the helper to follow a change.
pub const PATIENCE: Duration = Duration::from_secs(5);
const LOOK: Duration = Duration::from_millis(20);

/// The connection to the service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    #[default]
    Connecting,
    Connected,
    /// It was there and broke; the helper tries again by itself.
    Lost,
}

/// `share/helper.json`: what the helper says about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub pid: u32,
    /// When it started.
    pub since: i64,
    /// The change of the access file it has followed: rights that went before are ended.
    pub followed: u64,
    pub link: Link,
    /// Since when the link is so.
    pub link_since: i64,
    /// How often the link broke.
    pub breaks: u32,
    /// The devices that are there now, by id.
    pub connected: Vec<String>,
    /// Why it cannot do its work, when it cannot.
    pub problem: Option<String>,
}

/// Whether the helper runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Helper {
    Stopped,
    Starting,
    Running(Record),
}

impl Share {
    fn helper_lock(&self) -> PathBuf {
        self.dir().join("helper.lock")
    }

    fn open_helper_lock(&self) -> io::Result<File> {
        let path = self.helper_lock();
        OpenOptions::new().create(true).truncate(false).write(true).open(path)
    }

    fn record(&self) -> PathBuf {
        self.dir().join("helper.json")
    }

    /// Starts the helper when there is none and a document is shared. The caller holds the
    /// access file, so of many callers one starts it.
    pub(super) fn start(&self, held: &Held) -> Result<()> {
        if held.state.documents.is_empty() {
            return Ok(());
        }
        let Some(program) = &self.program else { return Ok(()) };
        let lock = self.open_helper_lock()?;
        if lock.try_lock().is_err() {
            return Ok(());
        }
        let _ = fs::remove_file(self.record());
        let mut c = Command::new(program);
        // Nothing of the caller's environment goes with it but where folio's files are.
        c.args(["share", "helper"]).env_clear();
        c.env("HOME", self.home.dir()).current_dir("/");
        if let Some(xdg) = self.home.state().parent() {
            c.env("XDG_STATE_HOME", xdg);
        }
        c.stdin(Stdio::from(lock)).stdout(Stdio::null()).stderr(Stdio::null());
        let failed = |e: io::Error| HostError::Refused(format!("the helper did not start: {e}"));
        let mut child = c.spawn().map_err(failed)?;
        // Reaps it when it ends before this process does.
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    /// Starts it again after the computer or somebody else ended it, when it has work.
    pub fn ensure(&self) -> Result<()> {
        if self.state()?.documents.is_empty() {
            return Ok(());
        }
        self.start(&self.hold()?)
    }

    /// Looks only: it starts and writes nothing.
    pub fn helper(&self) -> Result<Helper> {
        if !self.helper_lock().exists() {
            return Ok(Helper::Stopped);
        }
        // Beside a starter this look would take the lock from it.
        let _held = self.lock(true)?;
        if self.open_helper_lock()?.try_lock_shared().is_ok() {
            return Ok(Helper::Stopped);
        }
        let text = read_private(&self.record()).ok().flatten();
        let record = text.and_then(|t| serde_json::from_str(&t).ok());
        Ok(record.map_or(Helper::Starting, Helper::Running))
    }

    /// Waits until the helper has followed change `generation`, or is gone: the live sessions that
    /// lost their right are over then. False: it takes longer than `patience`.
    pub fn followed(&self, generation: u64, patience: Duration) -> Result<bool> {
        self.wait(patience, |h| match h {
            Helper::Stopped => true,
            Helper::Starting => false,
            Helper::Running(r) => r.followed >= generation,
        })
    }

    /// Waits until `is` says so of the helper; false after `patience`.
    pub fn wait(&self, patience: Duration, is: impl Fn(&Helper) -> bool) -> Result<bool> {
        let end = Instant::now() + patience;
        loop {
            if is(&self.helper()?) {
                return Ok(true);
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            std::thread::sleep(LOOK);
        }
    }

    /// Ends all access, then the helper. The order matters: with nothing shared nobody starts it
    /// again, and it leaves by itself. One that does not is killed.
    pub fn stop(&self, now: i64, patience: Duration) -> Result<()> {
        self.disable_all(now)?;
        if self.wait(patience, |h| *h == Helper::Stopped)? {
            return Ok(());
        }
        #[cfg(unix)]
        if let Helper::Running(r) = self.helper()?
            && let Some(pid) = i32::try_from(r.pid).ok().and_then(rustix::process::Pid::from_raw)
        {
            let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
        }
        match self.wait(patience, |h| *h == Helper::Stopped)? {
            true => Ok(()),
            false => Err(HostError::Refused("access is off, but the helper does not end".into())),
        }
    }
}

/// The helper's own hold of its place, in its process.
pub struct Duty {
    share: Share,
    lock: File,
}

impl Duty {
    /// Takes the lock that came as the input. Refused to a process nobody started as the helper.
    #[cfg(unix)]
    pub fn inherited(share: &Share) -> Result<Duty> {
        use std::os::fd::AsFd;
        use std::os::unix::fs::MetadataExt;
        let lock = File::from(io::stdin().as_fd().try_clone_to_owned()?);
        let id = |m: io::Result<fs::Metadata>| m.ok().map(|m| (m.dev(), m.ino()));
        let there = id(fs::metadata(share.helper_lock()));
        if there.is_none() || there != id(lock.metadata()) || lock.try_lock().is_err() {
            return Err(HostError::Refused(
                "folio starts its helper by itself: `folio share on FILE`".into(),
            ));
        }
        Ok(Duty {
            share: share.clone(),
            lock,
        })
    }

    #[cfg(not(unix))]
    pub fn inherited(_: &Share) -> Result<Duty> {
        Err(HostError::Refused("this build of folio has no helper".into()))
    }

    /// The same for a test that is the helper itself.
    pub fn taken(share: &Share) -> Result<Duty> {
        let _held = share.hold()?;
        let lock = share.open_helper_lock()?;
        lock.try_lock()
            .map_err(|_| HostError::Refused("the helper runs".into()))?;
        Ok(Duty {
            share: share.clone(),
            lock,
        })
    }

    pub fn say(&self, record: &Record) -> Result<()> {
        let text = serde_json::to_string_pretty(record).map_err(io::Error::other)?;
        Ok(write_private(&self.share.record(), &text)?)
    }

    /// Leaves when nothing is shared. False: somebody shared a document in the meantime.
    pub fn leave(&self) -> Result<bool> {
        let held = self.share.hold()?;
        if !held.state.documents.is_empty() {
            return Ok(false);
        }
        let _ = fs::remove_file(self.share.record());
        self.lock.unlock()?;
        Ok(true)
    }
}
