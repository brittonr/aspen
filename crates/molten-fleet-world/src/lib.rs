//! Unified Fleet `WorldHead` Prolly-Tree state plane, O(log N) Merkle diff sync,
//! fail-closed proof-gated `WorldPromotion`, deterministic fleet policy admission,
//! and witnessed incident replay for Aspen.
//!
//! This crate is 100% deterministic pure core: `#![forbid(unsafe_code)]`, zero ambient
//! clock/RNG/env/filesystem reads, and zero duplicated crypto/Prolly-Tree primitives
//! (built directly on `molten-core::prolly_map`, `molten-core::world_head`,
//! `content-identity-core`, `blake3`, and `ed25519-dalek`).

#![forbid(unsafe_code)]

pub mod delta;
pub mod digest;
pub mod error;
pub mod namespace;
pub mod policy;
pub mod promotion;
pub mod replay;
pub mod world;

pub use delta::*;
pub use digest::*;
pub use error::*;
pub use namespace::*;
pub use policy::*;
pub use promotion::*;
pub use replay::*;
pub use world::*;
