// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.
#![cfg_attr(not(test), feature(prelude_import))]
#![cfg_attr(not(test), allow(internal_features))]

//! Pure protocol-session and sans-I/O protocol kernel.
//!
//! The crate owns the transport-neutral protocol model over canonical packed Preserves values:
//! manifests and their registries, the lowering of a protocol onto a registry-numbered
//! choreography, endpoint-local states, session states, messages, operation receipts, the
//! endpoint transition, the lifecycle gate, typed-facade receipts, payload access, and the sans-I/O
//! transition core. Every receipt identity is BLAKE3 over canonical packed bytes. It links no
//! Tokio, Iroh, Redb, Trellis, socket, clock, entropy or filesystem code.
//!
//! Projection enters through the [`choreography::Projector`] port: the `molten` shell
//! (`src/protocol/`) binds it to Trellis's Verus-verified `choreography_projection`, which stays
//! the authority for projectability. Errors are the typed, classified [`denial::ProtocolError`];
//! the shell converts them with `Failure::from_kernel`, never by matching on text.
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
pub mod conversation;
pub mod denial;
pub mod manifest;
pub mod rules;
pub mod sansio;

#[cfg(test)]
mod tests;
