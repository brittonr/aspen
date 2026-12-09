//! Deterministic transition laws over durable namespace state.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod checkpointing;
mod journal;
mod keyspace;
mod reservations;
mod restart;

pub use checkpointing::*;
pub use journal::*;
pub use keyspace::*;
pub use reservations::*;
pub use restart::*;

use super::*;
use crate::accumulate::VecSink;

const SINGLE_AFFECTED_ITEM: u64 = 1;

/// A collection length as `u64`. No Rust target has pointers wider than 64 bits, so the widening is
/// lossless.
const fn length_u64(length: usize) -> u64 {
    length as u64
}

fn state_issues(profile: &DurableStateProfile, state: &DurableState) -> Vec<DurabilityIssue> {
    validate_namespace_descriptor(profile, &state.descriptor).err().unwrap_or_default()
}

fn validate_request_scope(
    state: &DurableState,
    adapter_id: &str,
    namespace_id: &str,
    generation: u64,
    issues: &mut impl VecSink<DurabilityIssue>,
) {
    if adapter_id != state.descriptor.adapter_id {
        issues.push_item(DurabilityIssue::AdapterMismatch);
    }
    if namespace_id != state.descriptor.namespace_id {
        issues.push_item(DurabilityIssue::NamespaceMismatch);
    }
    validate_generation(state, generation, issues);
}

fn validate_generation(state: &DurableState, generation: u64, issues: &mut impl VecSink<DurabilityIssue>) {
    if generation != state.descriptor.generation {
        issues.push_item(DurabilityIssue::GenerationMismatch {
            expected: state.descriptor.generation,
            actual: generation,
        });
    }
}

fn validate_level(
    profile: &DurableStateProfile,
    domain: &AtomicityDomain,
    level: DurabilityLevel,
    issues: &mut impl VecSink<DurabilityIssue>,
) {
    if !profile.supported_levels.contains(&level) || !domain.supported_levels.contains(&level) {
        issues.push_item(DurabilityIssue::UnsupportedDurability(level));
    }
}

fn validate_payload(
    profile: &DurableStateProfile,
    state: &DurableState,
    value: &[u8],
    value_ref: &str,
    issues: &mut impl VecSink<DurabilityIssue>,
) {
    if value.is_empty() {
        issues.push_item(DurabilityIssue::EmptyValue);
    }
    if !crate::fabric::valid_blake3_ref(value_ref) {
        issues.push_item(DurabilityIssue::MalformedContentRef("value-ref"));
    }
    let value_bytes = length_u64(value.len());
    if value_bytes > profile.max_operation_bytes {
        issues.push_item(DurabilityIssue::ByteLimitExceeded {
            actual: value_bytes,
            maximum: profile.max_operation_bytes,
        });
    }
    let projected = state.buffered_bytes.saturating_add(state.durable_bytes).saturating_add(value_bytes);
    let maximum = state.descriptor.quota_bytes.min(profile.max_namespace_bytes);
    if projected > maximum {
        issues.push_item(DurabilityIssue::NamespaceQuotaExceeded {
            actual: projected,
            maximum,
        });
    }
}

fn checked_add_bytes(left: u64, right: u64) -> Result<u64, Vec<DurabilityIssue>> {
    left.checked_add(right).ok_or_else(|| vec![DurabilityIssue::CollectionLimitExceeded])
}

fn ensure_quota(state: &DurableState) -> Result<(), Vec<DurabilityIssue>> {
    let total = checked_add_bytes(state.buffered_bytes, state.durable_bytes)?;
    if total > state.descriptor.quota_bytes {
        return Err(vec![DurabilityIssue::NamespaceQuotaExceeded {
            actual: total,
            maximum: state.descriptor.quota_bytes,
        }]);
    }
    Ok(())
}
