//! folio-core is pure: no network, no files, no other way out of the process, neither in the crates
//! it is built with nor in its own code. What only its tests use does not count.

#[path = "pure/deps.rs"]
pub mod deps;
#[path = "pure/source.rs"]
pub mod source;
