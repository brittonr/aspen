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

pub use aspen_sdk_macros::actor;
pub use aspen_sdk_macros::service;
pub use bridge::ActorPort;
pub use bridge::BlobPort;
pub use bridge::DataspacePort;
pub use bridge::FabricHost;
pub use bridge::MAX_QUERY_MATCHES;
pub use bridge::StatePort;
pub use bridge::TelemetryPort;
pub use bridge::TimePort;
pub use contract::ActorHandler;
pub use contract::ComponentDescriptor;
pub use contract::ComponentKind;
pub use contract::FabricInterface;
pub use contract::ServiceHandler;
pub use contract::dispatch_invoke;
pub use fault::ClientError;
pub use fault::ExecutionFence;
pub use fault::HostError;
pub use fault::HostErrorClass;
pub use molten_preserves_core::build;
pub use molten_preserves_core::identity::ContentRef;
pub use molten_preserves_core::identity::RefError;
pub use molten_preserves_core::model::PackedDouble;
pub use molten_preserves_core::model::PackedRecord;
pub use molten_preserves_core::model::PackedValue;
pub use molten_preserves_core::reader::DecodeLimits;
pub use molten_preserves_core::reader::failure::DecodeError;
pub use turn::ActorContext;
pub use turn::ActorHandle;
pub use turn::BlobHandle;
pub use turn::ClockHandle;
pub use turn::DataspaceHandle;
pub use turn::StateStore;
pub use turn::TelemetryHandle;
pub use wire::CodecError;
pub use wire::DEFAULT_DECODE_LIMITS;
pub use wire::DEFAULT_MAX_PAYLOAD_BYTES;
pub use wire::PreservesCodec;
pub use wire::canonical_content_ref;
pub use wire::decode_canonical_bytes;
pub use wire::encode_canonical_bytes;

/// Canonical WIT package identifier for the closed Fabric component world.
pub const WIT_PACKAGE: &str = "aspen:fabric@1.0.0";
/// Canonical WIT world identifier for `molten.wasm.component.fabric.v1`.
pub const WIT_WORLD: &str = "fabric-component";
/// Separately admitted Fabric Wasm component profile identifier.
pub const FABRIC_PROFILE_ID: &str = "molten.wasm.component.fabric.v1";
