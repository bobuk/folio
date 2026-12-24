//! Notifications and the badge (SPEC §7.1) over a host and a desk in memory: what counts as news,
//! when it goes out, where a press leads, and what waits. The clock moves only when a test says so.

#[path = "notifications/batch.rs"]
mod batch;
mod common;
#[path = "notifications/desk.rs"]
mod desk;
#[path = "notifications/events.rs"]
mod events;
#[path = "notifications/panel.rs"]
mod panel;
#[path = "notifications/press.rs"]
mod press;
#[path = "notifications/waits.rs"]
mod waits;
