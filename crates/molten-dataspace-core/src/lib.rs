// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.
#![cfg_attr(not(test), feature(prelude_import))]
#![cfg_attr(not(test), allow(internal_features))]

//! Pure runtime dataspace kernel for Aspen.
//!
//! The crate owns the runtime vocabulary the `molten` shell (`src/runtime/`) re-exports: boundary
//! errors, turn causes, facet states, predicate decisions and the spine contract records. It links
//! no Tokio, Redb, Iroh, Syndicate, clock, entropy, filesystem or network code; text rendering,
//! tracing and the Syndicate reference harness stay in the shell.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]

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

pub mod boundary;
pub mod dataspace;
pub mod predicates;
pub mod spine;
pub mod turn;
