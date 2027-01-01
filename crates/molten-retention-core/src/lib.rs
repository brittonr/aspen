#![feature(register_tool)]
#![register_tool(octet)]
// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.

//! Pure retention, custody, pin, and GC planning kernel for Aspen.
//!
//! The crate owns the retention vocabulary, the canonical retention artifacts (class profiles,
//! pins, reference indexes, evidence admissions, remote GC clearances and their live workflow,
//! GC plans, applies, execution gates, audits, receipts, tombstones, and candidate
//! explanations, bundles, profiles, and verifications), and the admission and gate decisions
//! over them. Stored artifacts are read through the [`port::Store`] port; the `molten` shell
//! (`src/retention/`) owns the store layout, every write, bundle materialization, and the Iroh
//! live workflow. Errors are the typed [`failure::KernelError`]; the shell maps each class to its
//! `Failure`.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

extern crate alloc;

#[cfg(not(test))]
#[allow(
    unused_imports,
    reason = "rustc's unused-import analysis does not count type names resolved through the prelude"
)]
pub(crate) mod prelude {
    pub use alloc::borrow::ToOwned;
    pub use alloc::boxed::Box;
    pub use alloc::format;
    pub use alloc::string::String;
    pub use alloc::string::ToString;
    pub use alloc::vec;
    pub use alloc::vec::Vec;
}

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[path = "continuity_holds/mod.rs"]
mod custody;

pub mod codec;
pub mod continuity_holds {
    pub use crate::custody::*;
}
pub mod digest;
pub mod failure;
pub mod guard;
pub mod holds;
pub mod peer;
pub mod port;
pub mod review;
pub mod screen;
pub mod sweep;
pub mod vocab;

#[cfg(test)]
mod tests;
