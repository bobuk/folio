//! folio-core: a plan or a Draft with its discussion, as data (SPEC §1, §2).
//!
//! - [`model`]: Document, Block, Decision, Thread, Message, Suggestion, Anchor, ids, versions.
//! - [`ops`]: [`apply`], pure: every op carries its preconditions.
//! - [`lookup`]: where the words of a thread are now, one answer for every reader.
//! - [`readiness`]: what still holds the document, by the host's [`Policy`].
//! - [`result`]: the immutable outcome, and what the person changed after Done.
//! - `markdown` (feature, on by default): the file format, parsed and printed losslessly.
//! - `tasks` (with `markdown`): what a finished document asks to do, as tasks to edit and send.
//!
//! No GUI, no async runtime, no IO.

pub mod error;
pub mod lookup;
#[cfg(feature = "markdown")]
pub mod markdown;
pub mod model;
pub mod ops;
pub mod policy;
pub mod readiness;
pub mod result;
#[cfg(feature = "markdown")]
pub mod tasks;

pub use error::{Error, ExitCode, Result, Thing};
pub use lookup::{Found, Target};
pub use model::*;
pub use ops::{Action, Changes, CharRange, Kind, NewBlock, Op, Over, PartRange, Revert, Stopped, apply, preview};
pub use policy::Policy;
pub use readiness::Readiness;
pub use result::{DoneChoice, DoneEdit, DoneHistory, DoneOp, Outcome};
