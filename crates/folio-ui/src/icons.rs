//! The line icons the window takes from CM.app's look (CM decision 316): 16 × 16, a 1.55
//! stroke in the current colour.

use rune::{Color, El, Icon, icon};

/// What waits for the person.
pub static WARN: Icon = Icon {
    name: "folio-warn",
    view: 16.0,
    body: r#"<path d="M8 2.3l6 10.6H2z" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M8 6.5v3M8 11.3v.2" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// The chosen one.
pub static CHECK: Icon = Icon {
    name: "folio-check",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="6" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M5.3 8.2l1.8 1.8 3.6-3.9" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub fn ic(i: &'static Icon, size: f32, color: Color) -> El {
    icon(i, size).color(color)
}
