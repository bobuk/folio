//! Code, diagrams and images are the host's to turn on (SPEC §1, §7): a host that says nothing of
//! them has the window as it was, and the window itself never opens a file or a connection.

#[path = "media_host/boundary.rs"]
mod boundary;
mod common;
#[path = "media_host/enabled.rs"]
mod enabled;
#[path = "common/media.rs"]
mod held;
#[path = "media_host/minimal.rs"]
mod minimal;
