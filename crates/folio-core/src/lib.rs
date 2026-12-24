//! folio-core: a plan or a Draft with its discussion, as data (SPEC §1, §2).
//!
//! - [`model`]: Document, Block, Decision, Thread, Message, Suggestion, Anchor, ids, versions.
//! - [`ops`]: [`apply`], pure: every op carries its preconditions.
//! - [`readiness`]: what still holds the document, by the host's [`Policy`].
//! - [`result`]: the immutable outcome.
//! - `markdown` (feature, on by default): the file format, parsed and printed losslessly.
//! - `tasks` (with `markdown`): what a finished document asks to do, as tasks to edit and send.
//!
//! No GUI, no async runtime, no IO.

pub mod error;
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
pub use model::*;
pub use ops::{Changes, CharRange, Kind, NewBlock, Op, PartRange, apply};
pub use policy::Policy;
pub use readiness::Readiness;
pub use result::Outcome;
