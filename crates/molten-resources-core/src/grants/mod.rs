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
use molten_preserves_core::bounded::VecSink;
use molten_preserves_core::build::*;
pub use pressure::*;
pub use receipts::*;
pub use transfer::*;

use crate::checks::*;
use crate::codec::*;
use crate::refusal::*;

const MAX_RESOURCE_SEQUENCE_ITEMS_U64: u64 = 4_096;
const _: () = assert!(MAX_RESOURCE_SEQUENCE_ITEMS_U64 > 0);

/// `{label} count {actual} exceeds bound {maximum}`.
fn ensure_within_bound(actual: u64, maximum: u64, label: &'static str) -> Result<()> {
    if actual <= maximum {
        return Ok(());
    }
    Err(ResourceError::Count(CountError::ExceedsBound {
        label,
        count: actual,
        maximum,
    }))
}

fn count_to_u64(count: usize, label: &'static str) -> Result<u64> {
    u64::try_from(count).map_err(|_| ResourceError::Count(CountError::Conversion { label, target: "u64" }))
}

/// `count`, raised to at least one, as a bounded host count.
fn bounded_positive_count(count: u64, maximum: u64, label: &'static str) -> Result<usize> {
    let normalized = count.max(1);
    ensure_within_bound(normalized, maximum, label)?;
    usize::try_from(normalized).map_err(|_| ResourceError::Count(CountError::Conversion { label, target: "usize" }))
}

/// Push `value`, denying before growth past the resource sequence bound.
fn push_bounded<T>(values: &mut impl VecSink<T>, value: T, label: &'static str) -> Result<()> {
    let total = values.item_count().checked_add(1).ok_or(ResourceError::Count(CountError::Overflow { label }))?;
    ensure_within_bound(count_to_u64(total, label)?, MAX_RESOURCE_SEQUENCE_ITEMS_U64, label)?;
    values.push_item(value);
    Ok(())
}
