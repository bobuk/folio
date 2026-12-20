//! The look mode (CM decision 300). Ported from CM.app (`crates/cm-app/src/theme_mode.rs`).

/// Which look a window draws: light, dark, as the system, or the opposite.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    Light,
    Dark,
    #[default]
    System,
    Inverted,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Light, Mode::Dark, Mode::System, Mode::Inverted];

    /// Dark or not, given what the system says.
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Mode::Light => false,
            Mode::Dark => true,
            Mode::System => system_dark,
            Mode::Inverted => !system_dark,
        }
    }

    /// The key the mode is saved under.
    pub fn key(self) -> &'static str {
        match self {
            Mode::Light => "light",
            Mode::Dark => "dark",
            Mode::System => "system",
            Mode::Inverted => "inverted",
        }
    }

    /// The mode saved under `key`.
    pub fn of_key(key: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.key() == key)
    }
}
