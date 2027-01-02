//! Snapshot creation, compaction, restore planning, and corruption marking.

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_durability.snapshot_recovery]
pub fn create_snapshot(
    profile: &DurableStateProfile,
    state: &DurableState,
    request: &SnapshotRequest,
) -> Result<DurableTransition, Vec<DurabilityIssue>> {
    let mut issues = state_issues(profile, state);
    validate_generation(state, request.generation, &mut issues);
    validate_level(profile, &state.descriptor.atomicity_domain, request.durability, &mut issues);
    for (label, content_ref) in [
        ("snapshot-ref", request.snapshot_ref.as_str()),
        ("snapshot-content-ref", request.content_ref.as_str()),
        ("ordered-state-ref", request.ordered_state_ref.as_str()),
    ] {
        if !crate::fabric::valid_blake3_ref(content_ref) {
            issues.push(DurabilityIssue::MalformedContentRef(label));
        }
    }
    let next_snapshot_count = state.snapshots.len().saturating_add(1);
    if length_u64(next_snapshot_count) > profile.max_snapshots {
        issues.push(DurabilityIssue::SnapshotLimitExceeded);
    }
    if state.snapshots.contains_key(&request.snapshot_ref) {
        issues.push(DurabilityIssue::DuplicateValue("snapshot-ref"));
    }
    if let Some(sequence) = request.covered_log_sequence
        && !state.durable_log.iter().any(|record| record.sequence == sequence)
    {
        issues.push(DurabilityIssue::SequenceMismatch {
            expected: state.durable_log.last().map_or(0, |record| record.sequence),
            actual: sequence,
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut next = state.clone();
    next.snapshots.insert(request.snapshot_ref.clone(), SnapshotRecord {
        kind: request.kind,
        snapshot_ref: request.snapshot_ref.clone(),
        content_ref: request.content_ref.clone(),
        source_namespace: state.descriptor.namespace_id.clone(),
        source_generation: request.generation,
        value_schema_ref: state.descriptor.value_schema_ref.clone(),
        covered_log_sequence: request.covered_log_sequence,
        ordered_state_ref: request.ordered_state_ref.clone(),
        durability: request.durability,
        corrupted: false,
    });
    debug_assert!(next.snapshots.contains_key(&request.snapshot_ref));
    debug_assert!(length_u64(next.snapshots.len()) <= profile.max_snapshots);
    Ok(DurableTransition {
        next,
        outcome: if request.durability.is_durable() {
            MutationOutcome::Durable
        } else {
            MutationOutcome::Buffered
        },
        operation: "create-snapshot".to_string(),
        affected_items: SINGLE_AFFECTED_ITEM,
        affected_bytes: 0,
        retry_safe: false,
        reconciliation_required: false,
    })
}

/// Retire every snapshot that `keep_snapshot_ref` supersedes: snapshots whose log coverage does not
/// exceed the kept snapshot's. The kept snapshot must be a valid durable snapshot, and checkpoints
/// and snapshots covering later records stay.
// r[impl molten.fabric_durability.snapshot_compaction]
pub fn retire_superseded_snapshots(
    profile: &DurableStateProfile,
    state: &DurableState,
    generation: u64,
    keep_snapshot_ref: &str,
    authority_ref: Option<&str>,
) -> Result<DurableTransition, Vec<DurabilityIssue>> {
    let mut issues = state_issues(profile, state);
    validate_generation(state, generation, &mut issues);
    validate_retention_authority(state, authority_ref, &mut issues);
    let coverage = covering_snapshot_sequence(state, keep_snapshot_ref, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut next = state.clone();
    next.snapshots.retain(|reference, snapshot| {
        reference == keep_snapshot_ref
            || snapshot.kind != SnapshotKind::Snapshot
            || snapshot.covered_log_sequence.is_some_and(|covered| covered > coverage)
    });
    let affected_items = u64::try_from(state.snapshots.len().saturating_sub(next.snapshots.len()))
        .map_err(|_| vec![DurabilityIssue::CollectionLimitExceeded])?;
    debug_assert!(next.snapshots.contains_key(keep_snapshot_ref));
    debug_assert!(next.snapshots.len() <= state.snapshots.len());
    Ok(DurableTransition {
        next,
        outcome: MutationOutcome::Durable,
        operation: "retire-superseded-snapshots".to_string(),
        affected_items,
        affected_bytes: 0,
        retry_safe: true,
        reconciliation_required: false,
    })
}

/// Truncate only records that a valid durable snapshot covers. `retain_from_sequence` must name a
/// retained durable record no later than one past the snapshot's coverage, so the log never empties
/// and no record outside the snapshot's coverage is removed.
// r[impl molten.fabric_durability.snapshot_compaction]
pub fn truncate_snapshot_covered(
    profile: &DurableStateProfile,
    state: &DurableState,
    input: &CoveredTruncationInput<'_>,
) -> Result<DurableTransition, Vec<DurabilityIssue>> {
    let mut issues = state_issues(profile, state);
    validate_generation(state, input.generation, &mut issues);
    validate_retention_authority(state, input.authority_ref, &mut issues);
    let coverage = covering_snapshot_sequence(state, input.snapshot_ref, &mut issues);
    let first_uncovered = coverage.saturating_add(SINGLE_AFFECTED_ITEM);
    if input.retain_from_sequence > first_uncovered {
        issues.push(DurabilityIssue::SequenceMismatch {
            expected: first_uncovered,
            actual: input.retain_from_sequence,
        });
    }
    if !state.durable_log.iter().any(|record| record.sequence == input.retain_from_sequence) {
        issues.push(DurabilityIssue::LogGap {
            expected: input.retain_from_sequence,
            actual: state.durable_log.first().map_or(0, |record| record.sequence),
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut transition = truncate_log(profile, state, LogTruncationInput {
        generation: input.generation,
        retain_from_sequence: input.retain_from_sequence,
        authority_ref: input.authority_ref,
    })?;
    "truncate-snapshot-covered".clone_into(&mut transition.operation);
    debug_assert!(input.retain_from_sequence <= first_uncovered);
    debug_assert_eq!(transition.operation, "truncate-snapshot-covered");
    Ok(transition)
}

/// Compaction requires the namespace's explicit retention authority; an unset authority never
/// matches.
fn validate_retention_authority(
    state: &DurableState,
    authority_ref: Option<&str>,
    issues: &mut impl VecSink<DurabilityIssue>,
) {
    if authority_ref.is_none() || state.descriptor.retention_authority_ref.as_deref() != authority_ref {
        issues.push_item(DurabilityIssue::RetentionAuthorityRequired);
    }
}

/// The log coverage of a valid, durable, uncorrupted snapshot of the namespace's schema.
fn covering_snapshot_sequence(
    state: &DurableState,
    snapshot_ref: &str,
    issues: &mut impl VecSink<DurabilityIssue>,
) -> u64 {
    let Some(snapshot) = state.snapshots.get(snapshot_ref) else {
        issues.push_item(DurabilityIssue::SnapshotNotFound);
        return 0;
    };
    validate_covering_snapshot(state, snapshot, issues);
    snapshot.covered_log_sequence.unwrap_or_else(|| {
        issues.push_item(DurabilityIssue::MalformedField("snapshot-coverage"));
        0
    })
}

fn validate_covering_snapshot(
    state: &DurableState,
    snapshot: &SnapshotRecord,
    issues: &mut impl VecSink<DurabilityIssue>,
) {
    if snapshot.corrupted {
        issues.push_item(DurabilityIssue::SnapshotCorrupt);
    }
    if snapshot.value_schema_ref != state.descriptor.value_schema_ref {
        issues.push_item(DurabilityIssue::SnapshotSchemaMismatch);
    }
    if !snapshot.durability.is_durable() {
        issues.push_item(DurabilityIssue::UnsupportedDurability(snapshot.durability));
    }
    if snapshot.kind != SnapshotKind::Snapshot {
        issues.push_item(DurabilityIssue::MalformedField("snapshot-kind"));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotRestoreInput<'a> {
    pub snapshot_ref: &'a str,
    pub target_generation: u64,
    pub expected_content_ref: &'a str,
}

// r[impl molten.fabric_durability.snapshot_recovery]
pub fn plan_snapshot_restore(
    state: &DurableState,
    input: SnapshotRestoreInput<'_>,
) -> Result<CheckpointRestorePlan, Vec<DurabilityIssue>> {
    let SnapshotRestoreInput {
        snapshot_ref,
        target_generation,
        expected_content_ref,
    } = input;
    let Some(snapshot) = state.snapshots.get(snapshot_ref) else {
        return Err(vec![DurabilityIssue::SnapshotNotFound]);
    };
    let mut issues = Vec::new();
    if snapshot.corrupted || snapshot.content_ref != expected_content_ref {
        issues.push(DurabilityIssue::SnapshotCorrupt);
    }
    if snapshot.value_schema_ref != state.descriptor.value_schema_ref {
        issues.push(DurabilityIssue::SnapshotSchemaMismatch);
    }
    let is_current_or_next = state
        .descriptor
        .generation
        .checked_add(SINGLE_AFFECTED_ITEM)
        .is_some_and(|next| target_generation == state.descriptor.generation || target_generation == next);
    if !is_current_or_next {
        issues.push(DurabilityIssue::GenerationMismatch {
            expected: state.descriptor.generation,
            actual: target_generation,
        });
    }
    if !snapshot.durability.is_durable() {
        issues.push(DurabilityIssue::UnsupportedDurability(snapshot.durability));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert!(!snapshot.corrupted);
    debug_assert_eq!(snapshot.content_ref, expected_content_ref);
    Ok(CheckpointRestorePlan {
        snapshot: snapshot.clone(),
        target_generation,
        restored_state_ref: snapshot.ordered_state_ref.clone(),
    })
}

pub fn mark_snapshot_corrupt(state: &DurableState, snapshot_ref: &str) -> Result<DurableState, DurabilityIssue> {
    let mut next = state.clone();
    let snapshot = next.snapshots.get_mut(snapshot_ref).ok_or(DurabilityIssue::SnapshotNotFound)?;
    snapshot.corrupted = true;
    Ok(next)
}
