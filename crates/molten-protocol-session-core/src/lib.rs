// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.
#![cfg_attr(not(test), feature(prelude_import))]
#![cfg_attr(not(test), allow(internal_features))]

//! Pure protocol-session and sans-I/O protocol kernel.
//!
//! The crate owns the transport-neutral protocol model: manifest inputs and registries, the
//! lowering of a protocol onto a registry-numbered choreography, the endpoint-local states a
//! projection yields, the admission rules every protocol name and reference passes, payload access
//! decisions, and the sans-I/O transition diagnostics. It links no Tokio, Iroh, Redb, Trellis,
//! socket, clock, entropy or filesystem code.
//!
//! Projection itself enters through the [`choreography::Projector`] port: the `molten` shell
//! (`src/protocol/`) binds it to Trellis's Verus-verified `choreography_projection`, which stays
//! the authority for projectability. Errors are the typed [`denial::ProtocolError`]; the shell
//! converts them to its invalid-harness `Failure` without matching on text.
// r[impl molten.fabric_transport.no_std_protocol_session_kernel]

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

pub mod choreography;
pub mod denial;
pub mod guard;
pub mod manifest;
pub mod rules;
pub mod sansio;

#[cfg(test)]
mod tests;
