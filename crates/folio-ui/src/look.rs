//! The look of the window: CM.app's (crate `folio-look`): its theme, mode and text size, the
//! colours of its Draft window, and the language. By default the window follows the look its
//! host gives ([`crate::Host::look`]: CM's prefs for the file host, CM's own state in CM.app);
//! a [`LookChoice`] overrides parts of it. Then the host may restyle the page
//! ([`crate::Host::restyle`]): its text, surfaces, spacing and colours.

use folio_look::{MainButton, Mode, Page, Saved, ThemeId, Tokens};
use rune::{Color, Cx, El, TextEdit, TextStyle, Transition, el, text_input};
use rune_kit::{Button, ButtonMetrics, ButtonSkin, ButtonVariant, BySize, ControlSize, Kit};

use crate::texts::{self, Lang};
use crate::win::Window;

/// What the person chose over CM's look (`folio open --theme --mode --size`); `None` parts
/// follow CM.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LookChoice {
    pub theme: Option<ThemeId>,
    pub mode: Option<Mode>,
    /// Points, one of [`folio_look::SIZES`].
    pub size: Option<u32>,
}

impl LookChoice {
    /// The theme, mode and size to draw with, over CM's saved look.
    pub fn over(&self, cm: &Saved) -> (ThemeId, Mode, u32) {
        (
            self.theme.unwrap_or(cm.theme),
            self.mode.unwrap_or(cm.mode),
            self.size.unwrap_or(cm.size),
        )
    }
}

/// What every view part needs.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub k: &'static Kit,
    /// The theme's own tokens (CM's marks read them).
    pub t: &'static Tokens,
    pub lang: Lang,
    /// Marks of what is new, links, the caret, the painted quote. A choice and the main button
    /// have their own colours in `page`.
    pub accent: Color,
    /// What waits for the person: a waiting decision, what holds Done.
    pub holds: Color,
    /// Words a suggestion takes out, and the ones it puts in.
    pub gone: Color,
    pub new: Color,
    /// The text styles, surfaces and spacing of the page, and the colours of a choice and of the
    /// main button.
    pub page: Page,
    /// How much of Done has its colour while it fills, from 0 to 1 ([`done_button`]).
    pub filled: f32,
}

impl Look {
    pub fn of(s: &Window, cx: &mut Cx<Window>) -> Look {
        let (theme, mode, size) = s.options.look.over(&s.cm);
        s.restyle(Look::new(theme, mode.dark(cx.system_dark()), size, s.lang()))
    }

    pub fn new(theme: ThemeId, dark: bool, size: u32, lang: Lang) -> Look {
        let (t, k) = folio_look::kit(theme, dark, size);
        Look {
            k,
            t,
            lang,
            accent: t.accent,
            holds: t.holds,
            gone: k.c.danger.fg,
            new: k.c.success.fg,
            page: Page::of(t, k),
            filled: 1.0,
        }
    }

    pub fn dark(&self) -> bool {
        self.t.bg.luminance() < 0.3
    }

    /// The selection colour of fields (CM's `sel`).
    pub fn sel(&self) -> Color {
        self.accent.alpha(if self.dark() { 0.18 } else { 0.14 })
    }

    /// The quiet fill of a field (CM's `fill`).
    pub fn fill(&self) -> Color {
        self.t.fg.alpha(if self.dark() { 0.06 } else { 0.05 })
    }

    pub fn tr(&self, key: &str) -> String {
        texts::t(self.lang, key).to_owned()
    }

    pub fn tf(&self, key: &str, args: &[(&str, &str)]) -> String {
        texts::tf(self.lang, key, args)
    }
}

/// A text field in the theme's colours, as CM's `style::field`: its text, caret, selection and
/// placeholder; on a quiet fill, so an empty field shows where it is.
pub fn field(edit: &TextEdit, font: TextStyle, placeholder: impl Into<String>, look: Look) -> El {
    text_input(edit, font)
        .color(look.t.fg)
        .caret(look.accent, look.sel())
        .placeholder(placeholder, look.t.fg.alpha(0.38))
        .padding(8.0)
        .radius(6.0)
        .fill(look.fill())
}

/// The main button of the page or of a field, in the colours the look gives it.
pub fn main_button(label: impl Into<String>, look: Look) -> Button {
    let b = Button::new(label).variant(ButtonVariant::Neutral);
    match look.page.main {
        None => b,
        Some(m) => b.skin_with(move |s| ButtonSkin {
            fill: m.fill,
            ink: m.ink,
            icon: m.ink,
            ..s
        }),
    }
}

/// The button that finishes the document: in colour once nothing holds it, grey before. When that
/// goes, the colour fills it from the left ([`Look::filled`]). A host with an action of its own
/// ([`crate::Parts::action`]) draws it with this one.
pub fn done_button(label: impl Into<String>, ready: bool, look: Look) -> Button {
    let full = look.page.main.unwrap_or(MainButton {
        fill: look.accent,
        ink: look.t.bg,
    });
    let grey = MainButton {
        fill: look.t.fg.alpha(if look.dark() { 0.12 } else { 0.08 }),
        ink: look.k.c.text_base,
    };
    let part = if ready { look.filled } else { 0.0 };
    let m = match part {
        0.0 => grey,
        1.0 => full,
        part => MainButton {
            fill: grey.fill,
            ink: grey.ink.mix(full.ink, part),
        },
    };
    let over = m.fill.mix(look.t.fg, 0.12);
    let b = Button::new(label);
    let size = |all: BySize<ButtonMetrics>| all.get(ControlSize::Regular);
    let radius = size(look.k.metrics.button.unwrap_or_else(|| ButtonMetrics::kit(look.k))).radius;
    let b = match part > 0.0 && part < 1.0 {
        true => b.leading(
            el().key("done-fill")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(radius)
                .fill(full.fill)
                .origin(0.0, 0.5)
                .scale_xy(part, 1.0)
                .transition(Transition::none())
                .inert(),
        ),
        false => b,
    };
    b.variant(ButtonVariant::Neutral).skin_with(move |s| ButtonSkin {
        fill: m.fill,
        hover: over,
        pressed: over,
        ink: m.ink,
        icon: m.ink,
        sheen: None,
        ring: None,
        shadows: Vec::new(),
        ..s
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast of two colours, 1..21.
    fn contrast(a: Color, b: Color) -> f32 {
        let (x, y) = (a.luminance() + 0.05, b.luminance() + 0.05);
        x.max(y) / x.min(y)
    }

    #[test]
    fn folios_marks_read_in_every_built_in_theme() {
        for theme in ThemeId::ALL {
            for dark in [false, true] {
                let l = Look::new(theme, dark, 13, Lang::Ru);
                let bg = l.k.c.bg_base;
                let marks = [
                    ("accent", l.accent, 3.0),
                    ("holds", l.holds, 2.5),
                    ("gone", l.gone, 3.0),
                    ("new", l.new, 3.0),
                ];
                for (what, c, least) in marks {
                    let got = contrast(c, bg);
                    assert!(got >= least, "{theme:?} dark={dark}: {what} {got:.2}");
                }
            }
        }
    }

    #[test]
    fn a_choice_overrides_only_its_parts() {
        let cm = Saved {
            theme: ThemeId::Nord,
            lang: "ru".into(),
            mode: Mode::Dark,
            size: 15,
        };
        assert_eq!(LookChoice::default().over(&cm), (ThemeId::Nord, Mode::Dark, 15));
        let mine = LookChoice {
            mode: Some(Mode::Light),
            ..LookChoice::default()
        };
        assert_eq!(mine.over(&cm), (ThemeId::Nord, Mode::Light, 15));
    }
}
