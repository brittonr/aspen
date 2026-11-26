// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.
#![cfg_attr(not(test), feature(prelude_import))]
#![cfg_attr(not(test), allow(internal_features))]

//! Pure coordination kernel for Aspen's control-plane primitives.
//!
//! The crate owns the coordination vocabulary (services, operations, read-consistency modes and
//! bounds), the committed coordination state (locks, queues, semaphores, rate limits, elections,
//! barriers and the service registry), fencing-token installation, and coordination time: clock
//! samples, the [`time::CoordinationClockPort`] a runtime samples once per admitted mutation,
//! sample admission, lease expiry, and the pure re-anchoring core of a clock basis change.
//!
//! It links no Redb, filesystem, clock, entropy, Tokio or `preserves` code. The live node monotonic
//! clock and the Redb persistence adapter stay in the `molten` shell (`src/coordination/`,
//! `src/raft/control/`), which converts the typed [`error::CoordinationError`] into its `Failure`.
// r[impl molten.coordination.no_std_coordination_and_registry_kernel]

extern crate alloc;

#[cfg(not(test))]
#[allow(
    unused_imports,
    reason = "rustc's unused-import analysis does not count type names resolved through the prelude"
)]
mod no_std_prelude {
    pub use alloc::borrow::ToOwned;
    pub use alloc::boxed::Box;
    pub use alloc::format;
    pub use alloc::string::String;
    pub use alloc::string::ToString;
    pub use alloc::vec;
    pub use alloc::vec::Vec;
    pub use core::prelude::rust_2024::*;
}

#[cfg(not(test))]
#[prelude_import]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub mod error;
pub mod refs;
pub mod registry;
pub mod state;
pub mod time;
pub mod tokens;
pub mod vocab;

#[cfg(test)]
mod tests;
