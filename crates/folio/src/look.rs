//! The window's look from the command line: `--theme`, `--mode`, `--size` over CM.app's look
//! (which the file host reads from CM's prefs, [`crate::window::FileHost::with_prefs`]).

use std::path::Path;

use folio_look::{Mode, SIZES, ThemeId};
use folio_ui::LookChoice;

use crate::cli::{LookArgs, ModeArg};
use crate::host::{HostError, Result};

/// The choice of the flags; a theme file is loaded here. Bad values are usage errors.
pub fn choice(args: &LookArgs) -> Result<LookChoice> {
    let theme = args.theme.as_deref().map(theme).transpose()?;
    let size = match args.size {
        Some(n) if !SIZES.contains(&n) => {
            return Err(HostError::Usage(format!("--size {n}: the sizes are 13, 15, 17 and 20")));
        }
        n => n,
    };
    let mode = args.mode.map(|m| match m {
        ModeArg::Light => Mode::Light,
        ModeArg::Dark => Mode::Dark,
        ModeArg::System => Mode::System,
        ModeArg::Inverted => Mode::Inverted,
    });
    Ok(LookChoice { theme, mode, size })
}

/// A built-in theme by its key, or a theme file by its path.
fn theme(id: &str) -> Result<ThemeId> {
    if let Some(t) = ThemeId::ALL.into_iter().find(|t| t.key() == id.replace('-', "_")) {
        return Ok(t);
    }
    let path = Path::new(id);
    if path.extension().is_some() && path.exists() {
        let loaded = folio_look::import::load(path).map_err(HostError::Usage)?;
        return Ok(folio_look::theme::register(loaded));
    }
    let keys: Vec<&str> = ThemeId::ALL.iter().map(|t| t.key()).collect();
    Err(HostError::Usage(format!(
        "--theme {id}: no such theme; the built-in ones are {}, or give a theme file",
        keys.join(", ")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(theme: Option<&str>, mode: Option<ModeArg>, size: Option<u32>) -> LookArgs {
        LookArgs {
            theme: theme.map(str::to_owned),
            mode,
            size,
        }
    }

    #[test]
    fn no_flags_follow_cm() {
        assert_eq!(choice(&LookArgs::default()).unwrap(), LookChoice::default());
    }

    #[test]
    fn flags_name_a_theme_a_mode_and_a_size() {
        let got = choice(&args(Some("rose-pine"), Some(ModeArg::Dark), Some(17))).unwrap();
        assert_eq!(
            got,
            LookChoice {
                theme: Some(ThemeId::RosePine),
                mode: Some(Mode::Dark),
                size: Some(17)
            }
        );
    }

    #[test]
    fn a_theme_file_is_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mine.yaml");
        let mut src = String::from("scheme: \"Mine\"\n");
        for i in 0..16 {
            src.push_str(&format!(
                "base0{i:X}: \"{:02x}{:02x}{:02x}\"\n",
                255 - i * 10,
                250 - i * 12,
                245 - i * 14
            ));
        }
        std::fs::write(&file, src).unwrap();
        let got = choice(&args(file.to_str(), None, None)).unwrap();
        let id = got.theme.unwrap();
        assert_eq!(id.name("ru"), "Mine");
    }

    #[test]
    fn a_bad_theme_or_size_is_a_usage_error() {
        for bad in [args(Some("sepia"), None, None), args(None, None, Some(14))] {
            let e = choice(&bad).unwrap_err();
            assert_eq!(e.exit_code(), 2, "{e}");
        }
    }
}
