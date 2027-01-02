//! Monotonic Raft fence-token ownership and claim transitions for Aspen job DAGs (`#![no_std]`).
//!
//! Ensures every job claim, execution start, lease renewal, failure, and completion carries a
//! strictly monotonic [`ClaimFenceToken`] `(term, log_index, sequence)`. Stale leaders or workers
//! whose leases have expired or been superseded can NEVER mutate or complete a fenced job.

mod guards;
mod model;
mod registry;

#[cfg(test)]
mod tests;

pub use model::ClaimFenceError;
pub use model::ClaimFenceToken;
pub use model::ClaimRequest;
pub use model::FencedClaim;
pub use model::OwnershipPhase;
pub use registry::CompleteClaimRequest;
pub use registry::FailClaimRequest;
pub use registry::FencedHolder;
pub use registry::FencedOwnershipTable;
pub use registry::RenewClaimRequest;

pub const JOB_FENCED_CLAIM_SCHEMA: &str = "aspen.job-dag.fenced-claim.v1";
