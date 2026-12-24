//! `folio.app`: macOS gives notifications, a name and an icon only to a program in a bundle, and
//! opens that bundle when a notification is pressed after folio ended. folio comes as one file
//! (Homebrew, cargo), so its first window makes the bundle in folio's own folder: a copy of this
//! very program, signed on this computer. A window then goes on as the program in it, in the same
//! process. A newer folio makes it anew. When any of this fails, the window opens without
//! notifications.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::host::store::{lock_file, own_folder};

/// How a bundle is signed; tests give their own.
pub type Sign<'a> = &'a dyn Fn(&Path) -> io::Result<()>;

/// The program the bundle was made of: another length or time is another folio.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Source {
    path: PathBuf,
    length: u64,
    changed: u128,
    version: String,
}

impl Source {
    fn of(program: &Path) -> io::Result<Source> {
        let m = fs::metadata(program)?;
        let changed = m.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default();
        Ok(Source {
            path: program.to_path_buf(),
            length: m.len(),
            changed: changed.as_nanos(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        })
    }
}

/// A bundle in the folder `dir`, for the app `id`.
#[derive(Clone, Debug)]
pub struct Bundle {
    dir: PathBuf,
    id: String,
}

impl Bundle {
    pub fn new(dir: PathBuf, id: &str) -> Bundle {
        Bundle { dir, id: id.to_owned() }
    }

    pub fn app(&self) -> PathBuf {
        self.dir.join("folio.app")
    }

    pub fn program(&self) -> PathBuf {
        self.app().join("Contents/MacOS/folio")
    }

    fn source(&self) -> Option<Source> {
        let text = fs::read(self.app().join("Contents/Resources/source.json")).ok()?;
        serde_json::from_slice(&text).ok()
    }

    /// The program that the bundle should be a copy of, when `current` runs: itself, or for the one
    /// in the bundle the program it was copied from. `None`: that one is gone, and the bundle is
    /// all there is.
    pub fn origin(&self, current: &Path) -> Option<PathBuf> {
        if current != self.program() {
            return Some(current.to_path_buf());
        }
        self.source().map(|s| s.path).filter(|p| p.is_file())
    }

    /// Makes the bundle of `program`, unless it is that already. True: it is a new one. It takes the
    /// place of the old one whole; windows that run from that one go on.
    pub fn ensure(&self, program: &Path, sign: Sign) -> io::Result<bool> {
        let wanted = Source::of(program)?;
        own_folder(&self.dir)?;
        let _alone = lock_file(&self.dir.join("lock"))?;
        if self.source().as_ref() == Some(&wanted) && self.program().is_file() {
            return Ok(false);
        }
        let new = tempfile::Builder::new().prefix(".new-").tempdir_in(&self.dir)?;
        let app = new.path().join("folio.app");
        let contents = app.join("Contents");
        fs::create_dir_all(contents.join("MacOS"))?;
        fs::create_dir_all(contents.join("Resources"))?;
        fs::write(contents.join("Info.plist"), self.info(&wanted.version))?;
        fs::write(contents.join("Resources/folio.icns"), icns(folio_ui::ICON))?;
        fs::write(contents.join("Resources/source.json"), serde_json::to_string(&wanted)?)?;
        fs::copy(program, contents.join("MacOS/folio"))?;
        sign(&app)?;
        let there = self.app();
        if there.exists() {
            fs::rename(&there, new.path().join("old.app"))?;
        }
        fs::rename(&app, &there)?;
        Ok(true)
    }

    fn info(&self, version: &str) -> String {
        let id = &self.id;
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key><string>{id}</string>
	<key>CFBundleName</key><string>folio</string>
	<key>CFBundleDisplayName</key><string>folio</string>
	<key>CFBundleExecutable</key><string>folio</string>
	<key>CFBundleIconFile</key><string>folio</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
	<key>CFBundleShortVersionString</key><string>{version}</string>
	<key>CFBundleVersion</key><string>{version}</string>
	<key>CFBundleDevelopmentRegion</key><string>en</string>
	<key>CFBundleLocalizations</key><array><string>en</string><string>ru</string><string>uk</string></array>
	<key>LSMultipleInstancesProhibited</key><false/>
	<key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
"#
        )
    }
}

/// An icon file with one picture: a PNG of 512 × 512.
fn icns(png: &[u8]) -> Vec<u8> {
    let entry = png.len() as u32 + 8;
    let mut out = Vec::with_capacity(png.len() + 16);
    out.extend(b"icns");
    out.extend((entry + 8).to_be_bytes());
    out.extend(b"ic09");
    out.extend(entry.to_be_bytes());
    out.extend(png);
    out
}

/// Signs the bundle on this computer, with no certificate. What the signature asks for is only the
/// name of the app, so the permission the person gave holds for the next version too.
#[cfg(target_os = "macos")]
pub fn sign(id: &str, app: &Path) -> io::Result<()> {
    let out = std::process::Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-", "--identifier", id])
        .arg(format!("-r=designated => identifier \"{id}\""))
        .arg(app)
        .output()?;
    if out.status.success() {
        return Ok(());
    }
    Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
}

/// Tells Launch Services of a new bundle, so a press on a notification finds it.
#[cfg(target_os = "macos")]
fn announce(app: &Path) {
    const TOOL: &str =
        "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    let _ = std::process::Command::new(TOOL).arg("-f").arg(app).output();
}

/// The process that went on as the program in the bundle: it does not do so again.
#[cfg(target_os = "macos")]
const INSIDE: &str = "FOLIO_APP_PROCESS";

/// Goes on as the program in the bundle of `dir`, with the same arguments, input and output; that
/// begins the program again, so nothing is done before it. It returns when this process is that
/// program already, or when there is no bundle to be had.
#[cfg(target_os = "macos")]
pub fn enter(dir: &Path, id: &str) {
    use std::os::unix::process::CommandExt;
    let me = std::process::id().to_string();
    if std::env::var_os(INSIDE).is_some_and(|v| v == *me) {
        return;
    }
    let bundle = Bundle::new(dir.to_path_buf(), id);
    let Ok(current) = std::env::current_exe().and_then(fs::canonicalize) else {
        return;
    };
    let Some(origin) = bundle.origin(&current) else {
        return;
    };
    match bundle.ensure(&origin, &|app| sign(id, app)) {
        Ok(true) => announce(&bundle.app()),
        Ok(false) if current == bundle.program() => return,
        Ok(false) => {}
        Err(_) => return,
    }
    let mut c = std::process::Command::new(bundle.program());
    c.args(std::env::args_os().skip(1)).env(INSIDE, me);
    // It comes back only when it could not start.
    let _ = c.exec();
}
