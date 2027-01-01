//! Pure `#![no_std]` laws for `molten-iroh-mesh-relay-v1` and per-scope
//! encrypted, scope-bound `SignedAddressHint` records.
//!
//! Keeps `molten-iroh-direct-lan-stream-v1` strictly fail-closed against relay
//! and discovery fallback. Hints and relays remain strictly non-authoritative
//! locators: every operation independently requires `Connection::remote_id()`,
//! active membership, and current UCAN/Basalt service authority.

// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod gates;
#[path = "locators.rs"]
mod hintaddr;
mod issues;
mod keys;
#[path = "allowlist.rs"]
mod permits;
mod types;

pub use gates::*;
pub use hintaddr::*;
pub use issues::*;
pub use keys::*;
pub use permits::*;
pub use types::*;

mod constants {
    pub const MESH_RELAY_PROFILE_ID: &str = "molten-iroh-mesh-relay-v1";
    pub const MESH_RELAY_HINT_SCHEMA: &str = "molten.fabric.transport.signed-address-hint.v1";

    pub const MAX_OPERATOR_RELAYS: u32 = 16;
    pub const MAX_HINT_ADDRS: u32 = 8;
    pub const MAX_HINT_CLOCK_SKEW_MS: u64 = 30_000;
    pub const MAX_HINT_TTL_MS: u64 = 900_000;
    pub const MAX_SCOPE_RECIPIENTS: u32 = 256;
    pub const MAX_ENCRYPTED_HINT_CIPHERTEXT_BYTES: u32 = 8_192;
    pub const HINT_NONCE_BYTES: usize = 24;
}

pub use constants::*;
