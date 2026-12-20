//! Themes as tokens (CM decision 149): a theme gives a few colours for the light and the dark
//! look; the rune-kit palette is derived from `bg`, `fg` and `accent`, and the app's own marks
//! (the two Waiting groups, the column hues) read the rest. Thirteen themes are built in, each
//! with a light and a dark look: CM's own three and ten popular ones (Nord, Rosé Pine, Dracula,
//! Catppuccin, Solarized, Gruvbox, Tokyo Night, Everforest, GitHub, One). More are loaded from a
//! token file or imported from VS Code and base16 themes ([`crate::import`]).
//!
//! Ported from CM.app (`crates/cm-app/src/theme.rs`); the names of the built-in themes come
//! with them here (CM kept them in its text catalog).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, RwLock};

use rune::Color;
use rune_kit::{Kit, PaletteSeed};
use serde::Deserialize;

pub use crate::mode::Mode;

/// A theme: one of the built-in ones, or one loaded in this run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeId {
    /// «Teal and coral», the default (CM decision 300).
    Cm,
    Mono,
    Colour,
    Nord,
    /// Rosé Pine, the dusty rose.
    RosePine,
    Dracula,
    Catppuccin,
    Solarized,
    Gruvbox,
    TokyoNight,
    Everforest,
    Github,
    One,
    /// Index into the loaded themes.
    Custom(u16),
}

/// The names of the built-in themes: (key, Russian, English, Ukrainian).
const NAMES: [(&str, &str, &str, &str); 13] = [
    ("cm", "CM", "CM", "CM"),
    ("mono", "Монохромная", "Monochrome", "Монохромна"),
    ("colour", "Цветная", "Colourful", "Кольорова"),
    ("nord", "Nord", "Nord", "Nord"),
    ("rose_pine", "Rosé Pine", "Rosé Pine", "Rosé Pine"),
    ("dracula", "Dracula", "Dracula", "Dracula"),
    ("catppuccin", "Catppuccin", "Catppuccin", "Catppuccin"),
    ("solarized", "Solarized", "Solarized", "Solarized"),
    ("gruvbox", "Gruvbox", "Gruvbox", "Gruvbox"),
    ("tokyo_night", "Tokyo Night", "Tokyo Night", "Tokyo Night"),
    ("everforest", "Everforest", "Everforest", "Everforest"),
    ("github", "GitHub", "GitHub", "GitHub"),
    ("one", "One", "One", "One"),
];

impl ThemeId {
    /// The built-in themes, in the order the pickers show them.
    pub const ALL: [ThemeId; 13] = [
        ThemeId::Cm,
        ThemeId::Mono,
        ThemeId::Colour,
        ThemeId::Nord,
        ThemeId::RosePine,
        ThemeId::Dracula,
        ThemeId::Catppuccin,
        ThemeId::Solarized,
        ThemeId::Gruvbox,
        ThemeId::TokyoNight,
        ThemeId::Everforest,
        ThemeId::Github,
        ThemeId::One,
    ];

    /// The key a built-in theme is saved under and named by; empty for a loaded one.
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::Cm => "cm",
            ThemeId::Mono => "mono",
            ThemeId::Colour => "colour",
            ThemeId::Nord => "nord",
            ThemeId::RosePine => "rose_pine",
            ThemeId::Dracula => "dracula",
            ThemeId::Catppuccin => "catppuccin",
            ThemeId::Solarized => "solarized",
            ThemeId::Gruvbox => "gruvbox",
            ThemeId::TokyoNight => "tokyo_night",
            ThemeId::Everforest => "everforest",
            ThemeId::Github => "github",
            ThemeId::One => "one",
            ThemeId::Custom(_) => "",
        }
    }

    /// The key a theme is saved under in the prefs: a built-in one's key, `file:<path>` for a
    /// loaded one.
    pub fn saved_key(self) -> String {
        match self {
            ThemeId::Custom(_) => format!("file:{}", path_of(self).unwrap_or_default()),
            t => t.key().into(),
        }
    }

    /// The theme saved under `key` ([`ThemeId::saved_key`]) among the themes there are now.
    pub fn of_saved_key(key: &str) -> Option<ThemeId> {
        ThemeId::every().into_iter().find(|t| t.saved_key() == key)
    }

    /// The name the person reads, in the language with this code (`ru`, `en`, `uk`; anything
    /// else is English, as CM's catalog).
    pub fn name(self, lang: &str) -> String {
        match self {
            ThemeId::Custom(i) => custom()
                .read()
                .map(|c| c.get(i as usize).map(|t| t.name.clone()))
                .ok()
                .flatten()
                .unwrap_or_default(),
            t => {
                let (_, ru, en, uk) = NAMES.iter().find(|n| n.0 == t.key()).copied().unwrap_or_default();
                match lang {
                    "ru" => ru,
                    "uk" => uk,
                    _ => en,
                }
                .to_owned()
            }
        }
    }

    /// Every theme there is now: the built-in ones, then the loaded ones.
    pub fn every() -> Vec<ThemeId> {
        let n = custom().read().map(|c| c.len()).unwrap_or(0);
        let mut all = ThemeId::ALL.to_vec();
        all.extend((0..n).map(|i| ThemeId::Custom(i as u16)));
        all
    }

    /// The next theme, for a switch that walks them.
    pub fn next(self) -> ThemeId {
        self.next_in(&ThemeId::every())
    }

    /// The theme after this one in `all`, back to the first after the last.
    pub fn next_in(self, all: &[ThemeId]) -> ThemeId {
        let i = all.iter().position(|t| *t == self).unwrap_or(0);
        all[(i + 1) % all.len()]
    }

    /// The token file of a built-in theme; empty for a loaded one.
    pub fn source(self) -> &'static str {
        match self {
            ThemeId::Cm => include_str!("../themes/cm.toml"),
            ThemeId::Mono => include_str!("../themes/mono.toml"),
            ThemeId::Colour => include_str!("../themes/colour.toml"),
            ThemeId::Nord => include_str!("../themes/nord.toml"),
            ThemeId::RosePine => include_str!("../themes/rose-pine.toml"),
            ThemeId::Dracula => include_str!("../themes/dracula.toml"),
            ThemeId::Catppuccin => include_str!("../themes/catppuccin.toml"),
            ThemeId::Solarized => include_str!("../themes/solarized.toml"),
            ThemeId::Gruvbox => include_str!("../themes/gruvbox.toml"),
            ThemeId::TokyoNight => include_str!("../themes/tokyo-night.toml"),
            ThemeId::Everforest => include_str!("../themes/everforest.toml"),
            ThemeId::Github => include_str!("../themes/github.toml"),
            ThemeId::One => include_str!("../themes/one.toml"),
            ThemeId::Custom(_) => "",
        }
    }
}

/// The app's tokens for one look of one theme.
#[derive(Clone, Debug, PartialEq)]
pub struct Tokens {
    pub bg: Color,
    pub fg: Color,
    pub accent: Color,
    /// The mark of «Holds work»: what waits for the person.
    pub holds: Color,
    /// The mark of «Look».
    pub look: Color,
    /// One hue per Ticket column, Board order.
    pub columns: [Color; 6],
}

/// A theme loaded in this run.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub name: String,
    /// Where it came from, to load it again next time.
    pub path: String,
    pub light: Tokens,
    pub dark: Tokens,
}

fn custom() -> &'static RwLock<Vec<Loaded>> {
    static C: OnceLock<RwLock<Vec<Loaded>>> = OnceLock::new();
    C.get_or_init(|| RwLock::new(Vec::new()))
}

/// Adds a loaded theme (or replaces one from the same path) and gives its id.
pub fn register(t: Loaded) -> ThemeId {
    let mut c = custom().write().unwrap_or_else(|p| p.into_inner());
    let i = match c.iter().position(|x| x.path == t.path && !t.path.is_empty()) {
        Some(i) => {
            c[i] = t;
            kits()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .retain(|k, _| k.0 != i as u16);
            crate::size::forget(ThemeId::Custom(i as u16));
            i
        }
        None => {
            c.push(t);
            c.len() - 1
        }
    };
    ThemeId::Custom(i as u16)
}

/// The path a loaded theme came from.
pub fn path_of(id: ThemeId) -> Option<String> {
    let ThemeId::Custom(i) = id else { return None };
    custom().read().ok()?.get(i as usize).map(|t| t.path.clone())
}

#[derive(Deserialize)]
struct File {
    light: LookFile,
    dark: LookFile,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LookFile {
    bg: String,
    fg: String,
    accent: String,
    holds: String,
    look: String,
    columns: [String; 6],
}

/// A `#rrggbb` colour (or `#rrggbbaa`; the alpha is dropped).
pub fn color(s: &str) -> Result<Color, String> {
    let s = s.trim();
    let six = if s.len() == 9 { &s[..7] } else { s };
    rune::color::hex(six).ok_or_else(|| format!("`{s}` is not a #rrggbb colour"))
}

/// Parses a token file into its (light, dark) tokens.
pub fn try_parse(src: &str) -> Result<(Tokens, Tokens), String> {
    let f: File = toml::from_str(src).map_err(|e| e.to_string())?;
    let tokens = |l: &LookFile| -> Result<Tokens, String> {
        let mut columns = [Color::default(); 6];
        for (c, s) in columns.iter_mut().zip(&l.columns) {
            *c = color(s)?;
        }
        Ok(Tokens {
            bg: color(&l.bg)?,
            fg: color(&l.fg)?,
            accent: color(&l.accent)?,
            holds: color(&l.holds)?,
            look: color(&l.look)?,
            columns,
        })
    };
    Ok((tokens(&f.light)?, tokens(&f.dark)?))
}

/// Parses a built-in theme file. A broken built-in file is a bug: panics.
pub fn parse(src: &str) -> (Tokens, Tokens) {
    try_parse(src).unwrap_or_else(|e| panic!("theme: {e}"))
}

/// The kit of a look: the rune-kit palette from `bg`, `fg` and `accent`.
fn build(t: Tokens) -> (Tokens, Kit) {
    let mut kit = Kit::from_palette(PaletteSeed {
        bg: t.bg,
        fg: t.fg,
        accent: t.accent,
    });
    // The window's deep ground is the sidebar's (CM decision 316): a shade off the page.
    let dark = t.bg.luminance() < 0.3;
    kit.c.bg_deep = if dark {
        t.bg.mix(t.fg, 0.006)
    } else {
        t.bg.mix(t.fg, 0.05)
    };
    kit.c.bg_base = t.bg;
    (t, kit)
}

type KitCache = Mutex<HashMap<(u16, bool), &'static (Tokens, Kit)>>;

fn kits() -> &'static KitCache {
    static K: OnceLock<KitCache> = OnceLock::new();
    K.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The tokens and the kit of one theme in one look, built once.
pub fn get(id: ThemeId, dark: bool) -> &'static (Tokens, Kit) {
    static BUILT_IN: [[OnceLock<(Tokens, Kit)>; 2]; ThemeId::ALL.len()] =
        [const { [OnceLock::new(), OnceLock::new()] }; ThemeId::ALL.len()];
    if let ThemeId::Custom(i) = id {
        return get_custom(i, dark);
    }
    let i = ThemeId::ALL.iter().position(|t| *t == id).unwrap_or(0);
    BUILT_IN[i][dark as usize].get_or_init(|| {
        let (light, dark_t) = parse(id.source());
        build(if dark { dark_t } else { light })
    })
}

/// A loaded theme's kit; a theme that is gone falls back to a built-in one.
fn get_custom(i: u16, dark: bool) -> &'static (Tokens, Kit) {
    let mut cache = kits().lock().unwrap_or_else(|p| p.into_inner());
    if let Some(k) = cache.get(&(i, dark)) {
        return k;
    }
    let t = custom().read().ok().and_then(|c| c.get(i as usize).cloned());
    let Some(t) = t else {
        drop(cache);
        return get(ThemeId::Mono, dark);
    };
    let built: &'static (Tokens, Kit) = Box::leak(Box::new(build(if dark { t.dark } else { t.light })));
    cache.insert((i, dark), built);
    built
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_theme_parses_in_both_looks() {
        for id in ThemeId::ALL {
            let (light, dark) = parse(id.source());
            assert_ne!(light.bg, dark.bg, "{id:?}: light and dark share a background");
        }
    }

    /// WCAG contrast of two colours, 1..21.
    pub(crate) fn contrast(a: Color, b: Color) -> f32 {
        let (x, y) = (a.luminance() + 0.05, b.luminance() + 0.05);
        x.max(y) / x.min(y)
    }

    #[test]
    fn every_built_in_theme_reads_and_has_a_name_in_every_language() {
        for id in ThemeId::ALL {
            for look in [false, true] {
                let t = &get(id, look).0;
                assert!(contrast(t.fg, t.bg) >= 4.5, "{id:?} dark={look}: text");
                assert!(contrast(t.accent, t.bg) >= 3.0, "{id:?} dark={look}: accent");
                assert!(contrast(t.holds, t.bg) >= 2.5, "{id:?} dark={look}: waiting mark");
            }
            for lang in ["ru", "en", "uk"] {
                let n = id.name(lang);
                assert!(!n.is_empty(), "{id:?}: no name in {lang}");
            }
        }
        let keys: std::collections::HashSet<_> = ThemeId::ALL.iter().map(|t| t.key()).collect();
        assert_eq!(keys.len(), ThemeId::ALL.len(), "two themes share a key");
        assert_eq!(
            NAMES.map(|n| n.0),
            ThemeId::ALL.map(ThemeId::key),
            "names follow the order"
        );
    }

    #[test]
    fn the_mode_decides_the_look() {
        assert!(!Mode::Light.dark(true));
        assert!(Mode::Dark.dark(false));
        assert!(Mode::System.dark(true));
        assert!(!Mode::Inverted.dark(true));
    }

    #[test]
    fn a_bad_colour_is_named() {
        let bad = include_str!("../themes/mono.toml").replacen("#f6f6f5", "teal", 1);
        assert!(try_parse(&bad).unwrap_err().contains("`teal`"));
    }

    #[test]
    fn a_built_in_theme_is_found_by_its_saved_key() {
        for id in ThemeId::ALL {
            assert_eq!(ThemeId::of_saved_key(&id.saved_key()), Some(id));
        }
        assert_eq!(ThemeId::of_saved_key("no-such-theme"), None);
    }

    #[test]
    fn a_loaded_theme_joins_the_switch_and_draws() {
        let (light, dark) = parse(include_str!("../themes/colour.toml"));
        let id = register(Loaded {
            name: "Тест".into(),
            path: "/folio-look-test/a-loaded-theme.toml".into(),
            light,
            dark,
        });
        assert!(ThemeId::every().contains(&id));
        assert_eq!(id.name("ru"), "Тест");
        assert_eq!(get(id, true).0.bg, get(ThemeId::Colour, true).0.bg);
        assert_eq!(path_of(id).as_deref(), Some("/folio-look-test/a-loaded-theme.toml"));
        assert_eq!(
            ThemeId::of_saved_key("file:/folio-look-test/a-loaded-theme.toml"),
            Some(id)
        );
    }
}
