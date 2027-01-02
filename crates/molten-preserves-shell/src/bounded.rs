//! Bounded count helpers for the Preserves shell, delegating to `molten_preserves_core::bounded`.

use molten_preserves_core::bounded::Count;

pub(crate) struct CountLimit {
    pub(crate) count: usize,
    pub(crate) maximum: usize,
}

pub(crate) fn ensure_count_at_most(limit: CountLimit, label: &str) -> crate::Result<()> {
    Ok(molten_preserves_core::bounded::ensure_count_at_most(limit.count, limit.maximum, label)?)
}

pub(crate) fn usize_from_u64(value: u64, label: &str) -> crate::Result<usize> {
    Ok(value.to_usize(label)?)
}

pub(crate) fn u64_from_usize(value: usize, label: &str) -> crate::Result<u64> {
    Ok(value.to_u64(label)?)
}
