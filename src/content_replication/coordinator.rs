//! Multi-peer pull/push content replication coordinator: pure deterministic state machine
//! ([`TransferCoordinatorState`]) paired with a verified transfer runner
//! ([`VerifiedReplicationRunner`]) backed by [`crate::blocks::PersistentBlobStore`].
//!
//! Guarantees:
//! - Deduplicates already-present verified BLAKE3 chunks before scheduling transfers.
//! - Verifies every received chunk against its expected BLAKE3 digest, exact declared length, and
//!   maximum payload bound BEFORE committing to persistent storage.
//! - Fails closed on corrupted, oversized, unexpected, malformed, or duplicate chunks.

mod model;
mod runner;
mod state;
mod transitions;

pub use self::model::*;
pub use self::runner::*;
pub use self::state::*;

#[cfg(test)]
mod tests;
