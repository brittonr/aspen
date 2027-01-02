//! Resource grants, consumption, and backpressure: budget consumption against canonical grants,
//! mailbox overflow, assertion and adapter bounds, deterministic scheduling, job-stage placement,
//! and the receipts every decision emits.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod compute;
mod ledger;
mod model;
mod pressure;
mod receipts;
mod transfer;

pub use compute::*;
pub use ledger::*;
pub use model::*;
use molten_preserves_core::build::*;
pub use pressure::*;
pub use receipts::*;
pub use transfer::*;

use crate::checks::*;
use crate::codec::*;
use crate::refusal::*;

const MAX_RESOURCE_SEQUENCE_ITEMS_U64: u64 = 4_096;
const _: () = assert!(MAX_RESOURCE_SEQUENCE_ITEMS_U64 > 0);

#[derive(Clone, Copy)]
struct BoundCap(u64);

/// `{label} count {actual} exceeds bound {maximum}`.
fn ensure_within_bound(actual: u64, maximum: BoundCap, label: &'static str) -> Result<()> {
    if actual <= maximum.0 {
        return Ok(());
    }
    Err(ResourceError::Count(CountError::ExceedsBound {
        label,
        count: actual,
        maximum: maximum.0,
    }))
}

fn count_to_u64(count: usize, label: &'static str) -> Result<u64> {
    u64::try_from(count).map_err(|_| ResourceError::Count(CountError::Conversion { label, target: "u64" }))
}

/// `count`, raised to at least one, as a bounded host count.
fn bounded_positive_count(count: u64, maximum: BoundCap, label: &'static str) -> Result<usize> {
    let normalized = count.max(1);
    ensure_within_bound(normalized, maximum, label)?;
    usize::try_from(normalized).map_err(|_| ResourceError::Count(CountError::Conversion { label, target: "usize" }))
}

/// Deny before growth past the resource sequence bound.
fn check_sequence_addition(current_len: usize, label: &'static str) -> Result<()> {
    let total = current_len.checked_add(1).ok_or(ResourceError::Count(CountError::Overflow { label }))?;
    ensure_within_bound(count_to_u64(total, label)?, BoundCap(MAX_RESOURCE_SEQUENCE_ITEMS_U64), label)
}
