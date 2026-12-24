//! The versions of a block and the way back to one, over real files in the test's own folder:
//! what the history keeps and what it never does ([`kept`]), putting a version back ([`restore`]),
//! undoing an action of the person ([`undo`]), and both from the window ([`window`]).

mod common;
#[path = "block_history/kept.rs"]
mod kept;
#[path = "block_history/reactions.rs"]
mod reactions;
#[path = "block_history/restore.rs"]
mod restore;
#[path = "block_history/undo.rs"]
mod undo;
#[path = "block_history/window.rs"]
mod window;
