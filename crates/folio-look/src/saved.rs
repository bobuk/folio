//! CM.app's look as it keeps it: the main window saves the theme, the language, the mode, the
//! text size and the files of loaded themes in its rune prefs (`Prefs::open(APP_ID)`), and
//! every window follows them. Ported from CM.app (`crates/cm-app/src/look_state.rs`, `read` and
//! `write`); the app-wide state stays in CM.
//!
//! The file is `prefs.json` in rune's config folder of [`APP_ID`]: on macOS
//! `~/Library/Application Support/io.bobuk.cm/prefs.json`, elsewhere
//! `$XDG_CONFIG_HOME/io.bobuk.cm/prefs.json` (else `~/.config/…`); `RUNE_PREFS_DIR` replaces
//! the config folder, as in rune. [`read_file`] reads it without writing anything.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use rune::prefs::Prefs;

use crate::size::{DEFAULT_SIZE, SIZES};
use crate::theme::{self, Mode, ThemeId};

/// CM.app's app id: its prefs live in the config folder of this id.
pub const APP_ID: &str = "io.bobuk.cm";

/// The keys of the look in CM's prefs.
pub const THEME: &str = "look.theme";
pub const LANG: &str = "look.lang";
pub const FILES: &str = "look.files";
pub const MODE: &str = "look.mode";
pub const SIZE: &str = "look.text_size";

/// The look as kept in the prefs.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub theme: ThemeId,
    /// The language code (`ru`, `en`, `uk`); empty when none was saved.
    pub lang: String,
    pub mode: Mode,
    pub size: u32,
}

impl Default for Saved {
    /// What CM draws before anything is saved: its own theme, the system's mode, 13 pt.
    fn default() -> Saved {
        Saved {
            theme: ThemeId::Cm,
            lang: String::new(),
            mode: Mode::default(),
            size: DEFAULT_SIZE,
        }
    }
}

/// The saved values as read, before the rules.
#[derive(Clone, Debug, Default)]
pub struct Fields {
    pub theme: Option<String>,
    pub lang: Option<String>,
    pub files: Vec<String>,
    pub mode: Option<String>,
    pub size: Option<u32>,
}

impl Saved {
    /// The look of `fields`; the files of loaded themes are registered first, so a theme file
    /// comes back as its theme. Anything unknown is the default.
    pub fn of(fields: Fields) -> Saved {
        for path in &fields.files {
            if let Ok(t) = crate::import::load(Path::new(path)) {
                theme::register(t);
            }
        }
        let d = Saved::default();
        Saved {
            theme: fields
                .theme
                .as_deref()
                .and_then(ThemeId::of_saved_key)
                .unwrap_or(d.theme),
            lang: fields.lang.unwrap_or_default(),
            mode: fields.mode.as_deref().and_then(Mode::of_key).unwrap_or(d.mode),
            size: fields.size.filter(|s| SIZES.contains(s)).unwrap_or(d.size),
        }
    }
}

/// Reads the saved look from rune prefs.
pub fn read(prefs: &Prefs) -> Saved {
    Saved::of(Fields {
        theme: prefs.get::<String>(THEME),
        lang: prefs.get::<String>(LANG),
        files: prefs.get::<Vec<String>>(FILES).unwrap_or_default(),
        mode: prefs.get::<String>(MODE),
        size: prefs.get::<u32>(SIZE),
    })
}

/// Writes `look` and the files of every loaded theme.
pub fn write(prefs: &mut Prefs, look: &Saved) {
    let _ = prefs.set(THEME, &look.theme.saved_key());
    let _ = prefs.set(LANG, &look.lang);
    let files: Vec<String> = ThemeId::every().into_iter().filter_map(theme::path_of).collect();
    let _ = prefs.set(FILES, &files);
    let _ = prefs.set(MODE, &look.mode.key().to_owned());
    let _ = prefs.set(SIZE, &look.size);
}

/// The saved look in a prefs file, read only (rune's `Prefs` would move a broken file aside;
/// another app's file is not ours to touch). `None` when the file is missing or broken.
pub fn read_file(path: &Path) -> Option<Saved> {
    let src = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&src).ok()?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
    let files = v
        .get(FILES)
        .and_then(|f| f.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    Some(Saved::of(Fields {
        theme: s(THEME),
        lang: s(LANG),
        files,
        mode: s(MODE),
        size: v.get(SIZE).and_then(|x| x.as_u64()).and_then(|n| u32::try_from(n).ok()),
    }))
}

/// Where CM.app keeps its prefs, from the process environment.
pub fn cm_prefs_path() -> Option<PathBuf> {
    prefs_path_from(APP_ID, |k| std::env::var_os(k))
}

/// The prefs file of `app_id` as rune finds it, with the environment looked up through `var`.
pub fn prefs_path_from(app_id: &str, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let set = |k: &str| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = match set("RUNE_PREFS_DIR") {
        // rune makes characters a folder cannot hold `_`; CM's id has none.
        Some(base) => base.join(app_id),
        None => rune::dirs::AppDirs::from_env(app_id, &var)?.config().to_path_buf(),
    };
    Some(dir.join("prefs.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_is_saved_and_loaded_with_its_theme_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mine.toml");
        std::fs::write(&file, include_str!("../themes/colour.toml")).unwrap();
        let id = theme::register(crate::import::load(&file).unwrap());
        let look = Saved {
            theme: id,
            lang: "en".into(),
            mode: Mode::Inverted,
            size: 17,
        };
        let path = dir.path().join("prefs.json");
        write(&mut Prefs::at(path.clone()), &look);
        assert_eq!(read(&Prefs::at(path.clone())), look);
        assert_eq!(read_file(&path), Some(look));
        // Empty prefs: the defaults.
        let none = read(&Prefs::at(dir.path().join("none.json")));
        assert_eq!(none, Saved::default());
        assert_eq!(read_file(&dir.path().join("none.json")), None);
    }

    #[test]
    fn a_prefs_file_as_cm_writes_it_reads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        let cm = r#"{"look.files":[],"look.icon":"teal","look.lang":"ru","look.mode":"light",
            "look.term_size":14,"look.text_size":15,"look.theme":"catppuccin"}"#;
        std::fs::write(&path, cm).unwrap();
        let want = Saved {
            theme: ThemeId::Catppuccin,
            lang: "ru".into(),
            mode: Mode::Light,
            size: 15,
        };
        assert_eq!(read_file(&path), Some(want));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), cm, "read only");
    }

    #[test]
    fn unknown_values_are_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        std::fs::write(
            &path,
            r#"{"look.theme":"gone","look.mode":"sepia","look.text_size":14}"#,
        )
        .unwrap();
        assert_eq!(read_file(&path), Some(Saved::default()));
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(read_file(&path), None);
        assert!(path.exists(), "a broken file stays where it is");
    }

    #[test]
    fn cm_prefs_are_in_runes_config_folder_of_its_app_id() {
        let home = |k: &str| match k {
            "HOME" => Some(OsString::from("/Users/someone")),
            "XDG_CONFIG_HOME" => Some(OsString::from("/xdg")),
            _ => None,
        };
        let p = prefs_path_from(APP_ID, home).unwrap();
        assert!(p.ends_with("io.bobuk.cm/prefs.json"), "{}", p.display());
        if cfg!(target_os = "macos") {
            assert_eq!(
                p,
                Path::new("/Users/someone/Library/Application Support/io.bobuk.cm/prefs.json")
            );
        }
        let over = |k: &str| match k {
            "RUNE_PREFS_DIR" => Some(OsString::from("/prefs")),
            _ => home(k),
        };
        assert_eq!(
            prefs_path_from(APP_ID, over).unwrap(),
            Path::new("/prefs/io.bobuk.cm/prefs.json")
        );
    }
}
