#![feature(register_tool)]
#![register_tool(octet)]
#![no_std]
#![forbid(unsafe_code)]

//! Official `#![no_std]` + `alloc` guest SDK for the closed no-WASI `aspen:fabric@1.0.0`
//! (`molten.wasm.component.fabric.v1`) Wasm component world.
//!
//! Built directly on `molten-preserves-core` so guest and host share one canonical packed
//! Preserves encoder/decoder and BLAKE3 content-reference law byte-for-byte.
// r[impl molten.wasm_component.official_aspen_sdk]

extern crate alloc;

pub mod bridge;
pub mod contract;
pub mod fault;
pub mod mock;
pub mod turn;
pub mod wire;

/// Canonical packed Preserves value, identity, and decode-limit re-exports shared with the host.
pub mod preserves {
    pub use molten_preserves_core::build;
    pub use molten_preserves_core::identity::ContentRef;
    pub use molten_preserves_core::identity::RefError;
    pub use molten_preserves_core::model::PackedDouble;
    pub use molten_preserves_core::model::PackedRecord;
    pub use molten_preserves_core::model::PackedValue;
    pub use molten_preserves_core::reader::DecodeLimits;
    pub use molten_preserves_core::reader::failure::DecodeError;
}

pub use aspen_sdk_macros::actor;
pub use aspen_sdk_macros::service;

/// Canonical WIT package identifier for the closed Fabric component world.
pub const WIT_PACKAGE: &str = "aspen:fabric@1.0.0";
/// Canonical WIT world identifier for `molten.wasm.component.fabric.v1`.
pub const WIT_WORLD: &str = "fabric-component";
/// Separately admitted Fabric Wasm component profile identifier.
pub const FABRIC_PROFILE_ID: &str = "molten.wasm.component.fabric.v1";
