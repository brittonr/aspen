//! Count bounds on job graphs, refs, checks and stage values, with the deny-before-grow helpers
//! that enforce them.
//!
//! The helpers keep the job module's own refusal text (`{label} count {count} exceeds bound
//! {maximum}`), which differs from the shared `bounded` helpers' text and is embedded in receipt
//! diagnostics.

use molten_preserves_core::bounded::Count;

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod caps {
    pub const MAX_JOB_NODES: u64 = 256;
    pub const MAX_JOB_EDGES: u64 = 4_096;
    pub const MAX_JOB_ROOTS: u64 = MAX_JOB_NODES;
    pub const MAX_JOB_REFS: u64 = 4_096;
    pub const MAX_JOB_PORTS: u64 = 64;
    pub const MAX_JOB_CHECKS: u64 = 256;
    pub const MAX_JOB_STAGE_VALUES: u64 = 4_096;
    pub const MAX_JOB_INLINE_BYTES: u64 = 4_096;
    pub const MAX_REMOTE_EXECUTION_DIAGNOSTICS: u64 = 128;

    const _: () = assert!(MAX_JOB_NODES > 0);
    const _: () = assert!(MAX_JOB_ROOTS <= MAX_JOB_NODES);
    const _: () = assert!(MAX_JOB_EDGES >= MAX_JOB_NODES);
    const _: () = assert!(MAX_JOB_STAGE_VALUES >= MAX_JOB_NODES);
    const _: () = assert!(MAX_REMOTE_EXECUTION_DIAGNOSTICS > 0);
    const _: () = assert!(MAX_REMOTE_EXECUTION_DIAGNOSTICS <= MAX_JOB_CHECKS);
}

pub use self::caps::*;

/// `TryFromIntError`'s text, which `count_as_u64` refusals embed.
const OUT_OF_RANGE_CONVERSION: &str = "out of range integral type conversion attempted";

fn overflow(label: &str) -> WorkflowError {
    WorkflowError::rejected(format!("{label} count overflow"))
}

/// Deny a collection of `count` items above `maximum`.
pub fn ensure_count_at_most(count: impl Count, maximum: u64, label: &str) -> Result<()> {
    let actual = count.widened().ok_or_else(|| overflow(label))?;
    if actual <= maximum {
        return Ok(());
    }
    Err(WorkflowError::rejected(format!("{label} count {count} exceeds bound {maximum}")))
}

/// The sum of two counts, denied on overflow or above `maximum`.
pub fn checked_count_sum(counts: (impl Count, impl Count), maximum: u64, label: &str) -> Result<u64> {
    let total = counts
        .0
        .widened()
        .zip(counts.1.widened())
        .and_then(|(left, right)| left.checked_add(right))
        .ok_or_else(|| overflow(label))?;
    ensure_count_at_most(total, maximum, label)?;
    Ok(total)
}

/// Push `value`, denying growth past `maximum`.
pub fn push_bounded<T>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    value: T,
    maximum: u64,
    label: &str,
) -> Result<()> {
    checked_count_sum((values.item_count(), 1_u64), maximum, label)?;
    values.push_item(value);
    Ok(())
}

/// Append clones of `incoming`, denying growth past `maximum` before any item is added.
pub fn extend_cloned_bounded<T: Clone>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    incoming: &[T],
    maximum: u64,
    label: &str,
) -> Result<()> {
    checked_count_sum((values.item_count(), incoming.len()), maximum, label)?;
    values.reserve_items(incoming.len());
    values.extend_cloned_items(incoming);
    Ok(())
}

/// Insert into an ordered map, denying a new key past `maximum`.
pub fn insert_bounded<K: Ord, V>(
    values: &mut alloc::collections::BTreeMap<K, V>,
    entry: (K, V),
    maximum: u64,
    label: &str,
) -> Result<Option<V>> {
    if !values.contains_key(&entry.0) {
        checked_count_sum((values.len(), 1_u64), maximum, label)?;
    }
    Ok(values.insert(entry.0, entry.1))
}

/// A host or wire count as `u64`: `{field} out of range: {error}`.
pub fn count_as_u64(value: impl Count, field: &str) -> Result<u64> {
    value
        .widened()
        .ok_or_else(|| WorkflowError::rejected(format!("{field} out of range: {OUT_OF_RANGE_CONVERSION}")))
}
