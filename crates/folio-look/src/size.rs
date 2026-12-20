//! The interface text size (CM decision 297): the kit's type scale grown from its 13 pt base.
//! Ported from CM.app (`crates/cm-app/src/theme_size.rs`).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use rune::TextStyle;
use rune_kit::Kit;

use crate::theme::{ThemeId, Tokens, get};

/// The text sizes the person can pick, in points.
pub const SIZES: [u32; 4] = [13, 15, 17, 20];
/// The kit as it is.
pub const DEFAULT_SIZE: u32 = 13;

type Sized = Mutex<HashMap<(ThemeId, bool, u32), &'static (Tokens, Kit)>>;

fn sized() -> &'static Sized {
    static S: OnceLock<Sized> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Drops the grown kits of a theme loaded again.
pub(crate) fn forget(id: ThemeId) {
    sized()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .retain(|k, _| k.0 != id);
}

fn grow(t: TextStyle, f: f32) -> TextStyle {
    TextStyle {
        size: (t.size * f).round(),
        line_height: (t.line_height * f).round(),
        tracking: t.tracking * f,
        ..t
    }
}

/// The kit of a theme with its text at `size` points (13 is the kit as it is).
pub fn get_sized(id: ThemeId, dark: bool, size: u32) -> &'static (Tokens, Kit) {
    let base = get(id, dark);
    if size == DEFAULT_SIZE {
        return base;
    }
    let mut cache = sized().lock().unwrap_or_else(|p| p.into_inner());
    if let Some(k) = cache.get(&(id, dark, size)) {
        return k;
    }
    let f = size as f32 / DEFAULT_SIZE as f32;
    let mut kit = base.1.clone();
    let ty = &mut kit.ty;
    for s in [
        &mut ty.ui,
        &mut ty.ui_medium,
        &mut ty.ui_compact,
        &mut ty.small,
        &mut ty.small_medium,
        &mut ty.body,
        &mut ty.body_medium,
        &mut ty.text_small,
        &mut ty.text_small_medium,
        &mut ty.text_xsmall,
        &mut ty.text_xsmall_medium,
        &mut ty.mono,
    ] {
        *s = grow(*s, f);
    }
    let built: &'static (Tokens, Kit) = Box::leak(Box::new((base.0.clone(), kit)));
    cache.insert((id, dark, size), built);
    built
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_larger_size_grows_every_text_style() {
        let base = get(ThemeId::Cm, false).1.ty.ui.size;
        let big = get_sized(ThemeId::Cm, false, 17).1.ty.ui.size;
        assert_eq!(base, 13.0);
        assert_eq!(big, 17.0);
        assert!(std::ptr::eq(get_sized(ThemeId::Cm, false, 13), get(ThemeId::Cm, false)));
    }
}
