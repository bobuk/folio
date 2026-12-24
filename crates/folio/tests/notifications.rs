//! folio's own end of the notifications (SPEC §7.1): the mode it keeps, what its windows tell each
//! other, where a press goes, and how macOS and Linux are asked. The system is a fake one but in
//! `native.rs`, which asks the real one for nothing a person would see.
#![cfg(feature = "window")]

#[path = "notifications/borders.rs"]
mod borders;
mod common;
#[path = "notifications/docs.rs"]
mod docs;
#[path = "notifications/example.rs"]
mod example;
#[path = "notifications/fake.rs"]
mod fake;
#[path = "notifications/handlers.rs"]
mod handlers;
#[path = "notifications/native.rs"]
mod native;
#[path = "notifications/preferences.rs"]
mod preferences;
#[path = "notifications/whose.rs"]
mod whose;
#[path = "notifications/windows.rs"]
mod windows;
