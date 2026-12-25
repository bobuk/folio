//! Which agent answers a document when the person calls it (SPEC §5.1): the program, its folder,
//! the exact conversation and the limits it runs in, and the person's consent to them.
//!
//! All of it is in the user's private folder ([`Home`]), never in the document or beside it: a
//! file somebody sends cannot name a program or allow one. A record with a part this folio does
//! not know is refused, since the part may be a limit.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

use super::home::{DocFile, Home};
use super::{HostError, Result, limits, owner, store};

/// The version of each private record.
pub const VERSION: u32 = 1;

/// Environment variables by name: this process's, or a test's own.
pub type Env = BTreeMap<OsString, OsString>;

/// A variable that is set and not empty.
pub fn var(env: &Env, name: &str) -> Option<PathBuf> {
    env.get(std::ffi::OsStr::new(name))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The agent's program, as folio knows to start it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Claude Code.
    Claude,
    /// Codex.
    Codex,
    /// Another program that speaks folio's call protocol (docs/commands.md).
    Other,
}

/// What the called agent may do. A closed list: each kind of agent has a way to keep each one,
/// or the binding is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// Reads the folder and answers with folio's commands.
    Read,
    /// Changes files of the folder too.
    Edit,
}

/// The agent of one document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub folio_binding: u32,
    pub document: String,
    pub agent: Kind,
    /// How the window calls it.
    pub name: String,
    /// An absolute path: `PATH` is not asked again.
    pub program: String,
    pub directory: String,
    /// The exact conversation to go on with; none until a new one gave its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    pub access: Access,
    /// Rules of what it may never touch, in the agent's own form.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub denied: Vec<String>,
    /// Names of environment variables it gets over the usual ones. Never their values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pass_env: Vec<String>,
    pub bound_at: i64,
    /// folio made it from the environment of a command ([`super::speaker`]): the next
    /// conversation that works with the document takes its place, and its own conversation may
    /// ask for other rights.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_itself: bool,
}

/// The person allowed these very conditions for this document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Consent {
    pub folio_consent: u32,
    pub document: String,
    pub program: String,
    pub directory: String,
    pub access: Access,
    /// [`Conditions::mark`].
    pub conditions: String,
    pub at: i64,
}

/// What a call would do now, as checked on the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conditions {
    /// Where the program's links lead, when it is a link.
    pub real: Option<PathBuf>,
    /// The folder of folio's own files about the document, for an agent whose sandbox has to let
    /// folio's commands write there. The records of this module are never in it.
    pub state: Option<String>,
    /// Every rule it is started with: the binding's and those of the agent's settings now.
    pub denied: Vec<String>,
    /// Changes with the program (also its file), the folders and the rights.
    pub mark: String,
}

/// Why nothing can be started. The window has words for each.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unfit {
    #[error("{0} is not there or cannot be run")]
    Program(String),
    #[error("the folder {0} is not there any more")]
    Directory(String),
    #[error("{0}")]
    Limits(String),
    #[error("{0} is not a record this folio can trust")]
    Record(String),
}

impl Home {
    /// The private folder of `file`, by its real path: a link that leads to another file is
    /// another document.
    pub fn place(&self, file: &Path) -> Result<Place> {
        let doc = self.doc(file)?;
        if !doc.exists() {
            return Err(HostError::Missing(file.to_path_buf()));
        }
        Ok(Place {
            dir: doc.calls(),
            document: plain(&doc, "the document's path")?,
        })
    }
}

/// A path as text that is safe in a record and in a request: no line breaks or other controls.
fn plain(path: &Path, what: &str) -> Result<String> {
    path.to_str()
        .filter(|p| !p.chars().any(char::is_control))
        .map(str::to_string)
        .ok_or_else(|| HostError::Refused(format!("{what} is not plain text: no agent can be called for it")))
}

/// The private folder of one document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub dir: PathBuf,
    /// The document's real path.
    pub document: String,
}

impl Place {
    pub fn binding(&self) -> PathBuf {
        self.dir.join("binding.json")
    }

    pub fn consent(&self) -> PathBuf {
        self.dir.join("consent.json")
    }

    pub fn run(&self) -> PathBuf {
        self.dir.join("run.json")
    }

    /// The person asked to stop the run whose id is in it.
    pub fn stop(&self) -> PathBuf {
        self.dir.join("stop.json")
    }

    pub fn log(&self) -> PathBuf {
        self.dir.join("log.jsonl")
    }

    /// Held by the process that runs the agent, for as long as it lives.
    pub fn run_lock(&self) -> PathBuf {
        self.dir.join("run.lock")
    }

    /// Held, shared, by every open window of the document.
    pub fn window_lock(&self) -> PathBuf {
        self.dir.join("window.lock")
    }

    /// Opens a lock file of the folder, private as the records are.
    pub fn open(&self, lock: &Path) -> io::Result<File> {
        store::own_folder(&self.dir)?;
        let mut o = OpenOptions::new();
        o.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        o.open(lock)
    }

    /// Somebody holds `lock`. Asking takes nothing from anybody but a moment.
    pub fn held(&self, lock: &Path) -> bool {
        File::open(lock).is_ok_and(|f| matches!(f.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock)))
    }

    /// Somebody has `lock`, also shared with others.
    pub fn shared(&self, lock: &Path) -> bool {
        File::open(lock).is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
    }

    /// A record of this document; one that is damaged, foreign or newer is refused.
    pub fn read<T: DeserializeOwned + Record>(&self, path: &Path) -> std::result::Result<Option<T>, Unfit> {
        let bad = || Unfit::Record(path.display().to_string());
        let Some(text) = store::read_private(path).map_err(|_| bad())? else {
            return Ok(None);
        };
        let record: T = serde_json::from_str(&text).map_err(|_| bad())?;
        if record.version() != VERSION || record.document() != self.document {
            return Err(bad());
        }
        Ok(Some(record))
    }

    pub fn write(&self, path: &Path, record: &impl Serialize) -> io::Result<()> {
        store::own_folder(&self.dir)?;
        store::write_private(path, &serde_json::to_string_pretty(record)?)
    }
}

/// What every private record says about itself.
pub trait Record {
    fn version(&self) -> u32;
    fn document(&self) -> &str;
}

impl Record for Binding {
    fn version(&self) -> u32 {
        self.folio_binding
    }
    fn document(&self) -> &str {
        &self.document
    }
}

impl Record for Consent {
    fn version(&self) -> u32 {
        self.folio_consent
    }
    fn document(&self) -> &str {
        &self.document
    }
}

/// What the agent says about itself (`folio agent bind`).
#[derive(Clone, Debug)]
pub struct Asked {
    pub agent: Kind,
    pub name: Option<String>,
    pub program: Option<PathBuf>,
    pub directory: PathBuf,
    pub conversation: Option<String>,
    pub access: Access,
    pub denied: Vec<String>,
    pub pass_env: Vec<String>,
}

fn refused(m: impl Into<String>) -> HostError {
    HostError::Refused(m.into())
}

/// The program by its path, or by its name in the absolute folders of `PATH`. A relative folder
/// there would let the project give the program.
fn program(asked: &Asked, env: &Env) -> Result<PathBuf> {
    let found = match &asked.program {
        Some(p) => std::path::absolute(p)?,
        None => {
            let name = match asked.agent {
                Kind::Claude => "claude",
                Kind::Codex => "codex",
                Kind::Other => return Err(HostError::Usage("give --program PATH for another agent".into())),
            };
            let path = var(env, "PATH").unwrap_or_default();
            std::env::split_paths(&path)
                .filter(|d| d.is_absolute())
                .map(|d| d.join(name))
                .find(|p| runs(p))
                .ok_or_else(|| HostError::NotFound(format!("no program {name} in PATH; give --program PATH")))?
        }
    };
    if runs(&found) {
        return Ok(found);
    }
    Err(HostError::NotFound(format!(
        "{} is no program that can be run",
        found.display()
    )))
}

/// `p` is a file that may be executed.
pub fn runs(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else { return false };
    #[cfg(unix)]
    let may = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let may = true;
    meta.is_file() && may
}

/// The binding `asked` makes for `file`, checked: every limit in it is one folio can keep.
pub fn make(file: &DocFile, asked: &Asked, env: &Env, now: i64) -> Result<Binding> {
    super::read(file)?;
    let place = file.home().place(file)?;
    let directory = std::fs::canonicalize(&asked.directory)
        .ok()
        .filter(|d| d.is_dir())
        .ok_or_else(|| HostError::NotFound(format!("no folder {}", asked.directory.display())))?;
    if let Some(id) = &asked.conversation {
        limits::conversation(asked.agent, id).map_err(HostError::Usage)?;
    }
    let name = match (&asked.name, asked.agent) {
        (Some(n), _) if n.trim().is_empty() || n.len() > 60 || n.chars().any(char::is_control) => {
            return Err(HostError::Usage("--name is a short name in one line".into()));
        }
        (Some(n), _) => n.trim().to_string(),
        (None, Kind::Claude) => "Claude Code".into(),
        (None, Kind::Codex) => "Codex".into(),
        (None, Kind::Other) => return Err(HostError::Usage("give --name NAME for another agent".into())),
    };
    let mut binding = Binding {
        folio_binding: VERSION,
        document: place.document.clone(),
        agent: asked.agent,
        name,
        program: plain(&program(asked, env)?, "the program's path")?,
        directory: plain(&directory, "the folder's path")?,
        conversation: asked.conversation.clone(),
        access: asked.access,
        denied: asked.denied.clone(),
        pass_env: asked.pass_env.clone(),
        bound_at: now,
        by_itself: false,
    };
    binding.denied = conditions(&binding, file.home(), env)
        .map_err(|e| refused(e.to_string()))?
        .denied;
    Ok(binding)
}

/// Keeps `new` as the agent of its document. The same conversation, or a new one with no id yet,
/// never gets more rights than it asked for before. A binding folio made itself is no such limit:
/// nobody chose its rights, and the person is asked about the new ones.
pub fn bind(file: &DocFile, new: &Binding, me: &owner::Me) -> Result<()> {
    let place = file.home().place(file)?;
    let _held = still(file, &place, me)?;
    let old: Option<Binding> = place.read(&place.binding()).map_err(|e| refused(e.to_string()))?;
    if let Some(old) = old.filter(|b| !b.by_itself) {
        let same = old.agent == new.agent && (new.conversation.is_none() || new.conversation == old.conversation);
        let wider = new.access > old.access
            || old.denied.iter().any(|r| !new.denied.contains(r))
            || new.pass_env.iter().any(|v| !old.pass_env.contains(v));
        // One that folio made itself leaves the one an agent asked for as it is, with no error: only
        // here, under the lock, is it sure which one is kept.
        if new.by_itself {
            return Ok(());
        }
        if same && wider {
            return Err(refused(
                "the conversation would get more rights than it had; bind the conversation that has them",
            ));
        }
    }
    Ok(place.write(&place.binding(), new)?)
}

/// Forgets the agent of `file` and the consent. True when there was one.
pub fn unbind(file: &DocFile, me: &owner::Me) -> Result<bool> {
    let place = file.home().place(file)?;
    let _held = still(file, &place, me)?;
    let was = place.binding().exists();
    for p in [place.binding(), place.consent()] {
        match std::fs::remove_file(p) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(was)
}

/// The document's lock, when no called agent works on it and the caller is none.
fn still(file: &DocFile, place: &Place, me: &owner::Me) -> Result<store::Lock> {
    if me.called() {
        return Err(refused("an agent the person called does not choose who is called"));
    }
    let held = store::lock(file, super::now())?;
    if place.held(&place.run_lock()) {
        return Err(refused("the called agent works on the document; stop it first"));
    }
    Ok(held)
}

/// Checks on the disk that `b` can be started within its limits, and what it would be.
pub fn conditions(b: &Binding, home: &Home, env: &Env) -> std::result::Result<Conditions, Unfit> {
    let program = Path::new(&b.program);
    if !program.is_absolute() || !runs(program) {
        return Err(Unfit::Program(b.program.clone()));
    }
    let directory = Path::new(&b.directory);
    // A link put in its place would lead elsewhere.
    if std::fs::canonicalize(directory).ok().as_deref() != Some(directory) || !directory.is_dir() {
        return Err(Unfit::Directory(b.directory.clone()));
    }
    let denied = limits::check(b, home, env).map_err(Unfit::Limits)?;
    let state = match b.agent {
        Kind::Codex => {
            let doc = home.doc(Path::new(&b.document));
            let state = doc.and_then(|d| plain(d.state(), "the folder of folio's own files"));
            Some(state.map_err(|e| Unfit::Limits(e.to_string()))?)
        }
        _ => None,
    };
    let real = std::fs::canonicalize(program).map_err(|_| Unfit::Program(b.program.clone()))?;
    let rights = (&b.access, &b.denied, &b.pass_env);
    let whole = serde_json::to_vec(&(
        (&b.document, b.agent, &b.name, &b.program, &real, stamp(&real)),
        (&b.directory, rights),
    ));
    let mut whole = whole.map_err(|_| Unfit::Program(b.program.clone()))?;
    whole.extend(state.iter().flat_map(|s| s.bytes()));
    let mark = Sha256::digest(&whole).iter().map(|b| format!("{b:02x}")).collect();
    Ok(Conditions {
        real: (real != program).then_some(real),
        state,
        denied,
        mark,
    })
}

/// What changes when another file takes the program's place, also under the same name.
#[cfg(unix)]
fn stamp(program: &Path) -> Option<(u64, u64, i64, i64)> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(program).ok()?;
    let changed = m.ctime().wrapping_mul(1_000_000_000).wrapping_add(m.ctime_nsec());
    let written = m.mtime().wrapping_mul(1_000_000_000).wrapping_add(m.mtime_nsec());
    Some((m.ino(), m.len(), written, changed))
}

#[cfg(not(unix))]
fn stamp(program: &Path) -> Option<u64> {
    Some(std::fs::metadata(program).ok()?.len())
}
