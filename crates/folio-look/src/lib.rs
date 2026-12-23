//! folio-look: CM's look as a library, so CM.app's windows and folio's window draw the same.
//!
//! - [`theme`]: themes as tokens (CM decision 149): 13 built in, each light and dark; the
//!   rune-kit [`Kit`](rune_kit::Kit) of a look is derived from its `bg`, `fg` and `accent`.
//! - [`import`]: theme files: CM's tokens (`.toml`), VS Code (`.json`), base16 (`.yaml`).
//! - [`mode`]: light, dark, the system's, or the opposite (CM decision 300).
//! - [`size`]: the text size, 13/15/17/20 pt, the kit's type scale grown (CM decision 297).
//! - [`page`]: folio's page over a kit: text styles, surfaces, spacing, where the accent is used.
//! - [`saved`]: the look as CM.app keeps it in its prefs, and where they are.
//!
//! [`kit`] gives the tokens and the kit for a theme, a look and a size: the one call a window
//! needs. Ported from CM.app (`crates/cm-app/src/theme*.rs`, `look_state.rs`).

pub mod import;
pub mod mode;
pub mod page;
pub mod saved;
pub mod size;
pub mod theme;

pub use mode::Mode;
pub use page::{MainButton, Page, Spacing, Surface, Texts};
pub use saved::{APP_ID, Saved, cm_prefs_path};
pub use size::{DEFAULT_SIZE, SIZES, get_sized};
pub use theme::{Loaded, ThemeId, Tokens};

/// The tokens and the kit of `theme` in the dark or the light look, with text at `size` points.
pub fn kit(theme: ThemeId, dark: bool, size: u32) -> &'static (Tokens, rune_kit::Kit) {
    get_sized(theme, dark, size)
}
