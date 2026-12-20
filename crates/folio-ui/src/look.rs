//! The look of the window: OpenCode's kit for the system's light or dark mode (as CM.app), the
//! few colours of folio's own marks, and the language.

use rune::{Color, Cx, El, TextEdit, TextStyle, text_input};
use rune_kit::Kit;

use crate::texts::{self, Lang};

/// What every view part needs.
#[derive(Clone, Copy)]
pub struct Look {
    pub k: &'static Kit,
    pub lang: Lang,
    /// Marks of what is new, the chosen option, the painted quote.
    pub accent: Color,
    /// What holds Done: a waiting decision, a rewrite.
    pub holds: Color,
    /// Words a suggestion takes out, and the ones it puts in.
    pub gone: Color,
    pub new: Color,
}

impl Look {
    pub fn of<S>(lang: Lang, cx: &mut Cx<S>) -> Look {
        Look::new(lang, cx.system_dark())
    }

    pub fn new(lang: Lang, dark: bool) -> Look {
        let k = rune_theme_opencode::kit(dark);
        Look {
            k,
            lang,
            accent: rune_theme_opencode::brand(dark),
            holds: k.c.warning.icon,
            gone: k.c.danger.fg,
            new: k.c.success.fg,
        }
    }

    pub fn tr(&self, key: &str) -> String {
        texts::t(self.lang, key).to_owned()
    }

    pub fn tf(&self, key: &str, args: &[(&str, &str)]) -> String {
        texts::tf(self.lang, key, args)
    }
}

/// A text field in the kit's colours.
pub fn field(edit: &TextEdit, font: TextStyle, placeholder: impl Into<String>, look: Look) -> El {
    let k = look.k;
    text_input(edit, font)
        .color(k.c.text_base)
        .caret(look.accent, look.accent.alpha(0.25))
        .placeholder(placeholder, k.c.text_faint)
        .padding(8.0)
        .radius(6.0)
        .fill(k.c.bg_base)
        .border(1.0, k.c.border_weak)
}
