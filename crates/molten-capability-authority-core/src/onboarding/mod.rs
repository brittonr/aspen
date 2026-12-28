//! Pure `#![no_std]` bound [`JoinToken`] binding `(audience, target_endpoint, role, config_epoch,
//! expiry, nonce)` and durable two-phase single-use nonce consumption strictly separated from
//! Raft voter promotion.
// r[impl molten.peer_bootstrap.single_step_cluster_join]

mod codec;
mod journal;
mod policy;
mod voucher;

pub use journal::*;
pub use policy::*;
pub use voucher::*;

/// Domain separation context for bound [`JoinToken::digest_blake3`].
pub const BOUND_JOIN_TOKEN_DOMAIN: &str = "aspen.peer-bootstrap.join-token.v2";
/// Authenticated wire prefix required on every presented [`JoinToken`].
pub const JOIN_TOKEN_WIRE_PREFIX: &str = "aspen.join-token.v2:";
/// Maximum byte length of `target_endpoint`.
pub const MAX_TARGET_ENDPOINT_BYTES: usize = 256;
/// Maximum byte length of `wire_domain`.
pub const MAX_WIRE_DOMAIN_BYTES: usize = 128;
/// Maximum number of reserved/consumed nonce records tracked in a [`DurableNonceLedger`].
pub const MAX_NONCE_LEDGER_ENTRIES: usize = 16_384;
