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

/// The outline of the document.
pub static OUTLINE: Icon = Icon {
    name: "folio-outline",
    view: 16.0,
    body: r#"<path d="M2.5 4h.1M5.5 4h8M2.5 8h.1M7.5 8h6M2.5 12h.1M7.5 12h6" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// The search.
pub static SEARCH: Icon = Icon {
    name: "folio-search",
    view: 16.0,
    body: r#"<path d="M7 2.5a4.5 4.5 0 1 0 0 9a4.5 4.5 0 1 0 0-9M10.3 10.3L13.5 13.5" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// The document on another device.
pub static SHARE: Icon = Icon {
    name: "folio-share",
    view: 16.0,
    body: r#"<path d="M9.5 12.5H2.8a.8.8 0 0 1-.8-.8V4.3a.8.8 0 0 1 .8-.8h9.4a.8.8 0 0 1 .8.8v.7M5.5 14.5h4M10.8 7h2.4a.8.8 0 0 1 .8.8v5.4a.8.8 0 0 1-.8.8h-2.4a.8.8 0 0 1-.8-.8V7.8a.8.8 0 0 1 .8-.8z" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Notifications come.
pub static BELL: Icon = Icon {
    name: "folio-bell",
    view: 16.0,
    body: r#"<path d="M3.5 11.5h9l-1.2-1.8V7a3.3 3.3 0 0 0-6.6 0v2.7zM6.8 13.7h2.4" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// None does.
pub static BELL_OFF: Icon = Icon {
    name: "folio-bell-off",
    view: 16.0,
    body: r#"<path d="M3.5 11.5h9l-1.2-1.8V7a3.3 3.3 0 0 0-6.6 0v2.7zM6.8 13.7h2.4M2.5 2.5l11 11" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// The keys of the window.
pub static HELP: Icon = Icon {
    name: "folio-help",
    view: 16.0,
    body: r#"<path d="M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12M6.3 6.4a1.7 1.7 0 1 1 2.5 1.5c-.5.3-.8.6-.8 1.2M8 11.3v.1" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// The match before.
pub static UP: Icon = Icon {
    name: "folio-up",
    view: 16.0,
    body: r#"<path d="M4 10l4-4 4 4" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// The next match.
pub static DOWN: Icon = Icon {
    name: "folio-down",
    view: 16.0,
    body: r#"<path d="M4 6l4 4 4-4" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// A block with other words.
pub static CHANGED: Icon = Icon {
    name: "folio-changed",
    view: 16.0,
    body: r#"<path d="M3 13h2.6l7-7L10 3.4l-7 7zM8.6 4.8l2.6 2.6" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// A new block.
pub static ADDED: Icon = Icon {
    name: "folio-added",
    view: 16.0,
    body: r#"<path d="M8 3v10M3 8h10" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// A block that is gone.
pub static REMOVED: Icon = Icon {
    name: "folio-removed",
    view: 16.0,
    body: r#"<path d="M3 8h10" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// A clean copy of the document.
pub static COPY: Icon = Icon {
    name: "folio-clean-copy",
    view: 16.0,
    body: r#"<path d="M8 2.5v7M5.2 6.9L8 9.7l2.8-2.8M3 11v2.5h10V11" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Closes a panel.
pub static CLOSE: Icon = Icon {
    name: "folio-close",
    view: 16.0,
    body: r#"<path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.55" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub fn ic(i: &'static Icon, size: f32, color: Color) -> El {
    icon(i, size).color(color)
}
