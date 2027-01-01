#![feature(register_tool)]
#![register_tool(octet)]
// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.

//! Pure resource-governance kernel for Aspen (`molten::supplies`, alias `molten::supplies`).
//!
//! The crate owns resource grants with their consumption and backpressure receipts, runtime limit
//! admission against compiled hard caps, declarative resource records and their deletion gates,
//! the ordered admission chain and status-subresource isolation, dataspace watch cursors and
//! informer consistency, placement fit and taint/toleration matching, and the reconcile planner
//! and work queue, together with the canonical packed Preserves encodings of their records. It
//! links no clock, entropy, filesystem, network, or `preserves` crate code: values are
//! `molten-preserves-core` `PackedValue`s, and every refusal is a typed
//! [`refusal::ResourceError`] that the `molten` shell (`src/supplies/`) converts into its
//! `Failure` without changing class or text.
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

pub mod budgets;
mod checks;
mod codec;
pub mod controllers;
pub mod grants;
pub mod informers;
pub mod intake;
pub mod records;
pub mod refusal;
pub mod scheduling;

#[cfg(test)]
mod tests;
