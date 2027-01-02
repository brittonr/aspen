//! Recovery evaluation and simulated process crashes.

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The generation and schema diagnostics a recovery evaluation raises before its walks.
const NAMESPACE_DIAGNOSTICS: usize = 2;
/// The corruption and schema diagnostics one snapshot can raise.
const SNAPSHOT_DIAGNOSTICS: usize = 2;

// r[impl molten.fabric_durability.snapshot_recovery]
pub fn evaluate_recovery(state: &DurableState, inventory: &RecoveryInventory) -> RecoveryDecision {
    // At most one gap per log record, two diagnostics per snapshot, and one per effect.
    let mut diagnostics = Vec::with_capacity(
        NAMESPACE_DIAGNOSTICS
            .saturating_add(state.durable_log.len())
            .saturating_add(state.snapshots.len().saturating_mul(SNAPSHOT_DIAGNOSTICS))
            .saturating_add(state.effects.len()),
    );
    if state.descriptor.generation != inventory.active_generation {
        diagnostics.push(DurabilityIssue::StaleGeneration {
            active: inventory.active_generation,
            requested: state.descriptor.generation,
        });
    }
    if state.descriptor.value_schema_ref != inventory.expected_schema_ref {
        diagnostics.push(DurabilityIssue::SnapshotSchemaMismatch);
    }
    collect_log_gap_diagnostics(&state.durable_log, &mut diagnostics);
    for snapshot in state.snapshots.values() {
        if snapshot.corrupted {
            diagnostics.push(DurabilityIssue::SnapshotCorrupt);
        }
        if snapshot.value_schema_ref != inventory.expected_schema_ref {
            diagnostics.push(DurabilityIssue::SnapshotSchemaMismatch);
        }
    }
    for effect in state.effects.values() {
        if matches!(effect.phase, EffectTransactionPhase::Reserved | EffectTransactionPhase::Uncertain) {
            diagnostics.push(DurabilityIssue::UnresolvedEffect(effect.transaction_id.clone()));
        }
    }
    let disposition = recovery_disposition(&diagnostics, inventory);
    debug_assert_eq!(disposition == RecoveryDisposition::Admit, diagnostics.is_empty());
    debug_assert!(
        diagnostics.len()
            <= NAMESPACE_DIAGNOSTICS
                .saturating_add(state.durable_log.len())
                .saturating_add(state.snapshots.len().saturating_mul(SNAPSHOT_DIAGNOSTICS))
                .saturating_add(state.effects.len())
    );
    RecoveryDecision {
        disposition,
        diagnostics,
        durable_log_tail: state.durable_log.last().map(|record| record.sequence),
        snapshot_count: length_u64(state.snapshots.len()),
        unresolved_effect_count: length_u64(
            state
                .effects
                .values()
                .filter(|effect| {
                    matches!(effect.phase, EffectTransactionPhase::Reserved | EffectTransactionPhase::Uncertain)
                })
                .count(),
        ),
    }
}

// r[impl molten.fabric_durability.live_sim_parity]
pub fn simulate_process_crash(state: &DurableState) -> DurableTransition {
    let mut next = state.clone();
    let affected_items = length_u64(next.buffered_log.len());
    let affected_bytes = next.buffered_bytes;
    next.buffered_log.clear();
    next.buffered_bytes = 0;
    DurableTransition {
        next,
        outcome: MutationOutcome::FailedAfterPossibleMutation,
        operation: "simulated-process-crash".to_string(),
        affected_items,
        affected_bytes,
        retry_safe: false,
        reconciliation_required: affected_items > 0,
    }
}

fn collect_log_gap_diagnostics(log: &[LogRecord], diagnostics: &mut impl VecSink<DurabilityIssue>) {
    for pair in log.windows(ADJACENT_PAIR_WIDTH) {
        let expected = pair[0].sequence.saturating_add(SINGLE_AFFECTED_ITEM);
        if pair[1].sequence != expected {
            diagnostics.push_item(DurabilityIssue::LogGap {
                expected,
                actual: pair[1].sequence,
            });
        }
    }
}

fn recovery_disposition(diagnostics: &[DurabilityIssue], inventory: &RecoveryInventory) -> RecoveryDisposition {
    if diagnostics.is_empty() {
        return RecoveryDisposition::Admit;
    }
    let has_corruption = diagnostics
        .iter()
        .any(|issue| matches!(issue, DurabilityIssue::SnapshotCorrupt | DurabilityIssue::LogGap { .. }));
    let has_uncertain = diagnostics.iter().any(|issue| matches!(issue, DurabilityIssue::UnresolvedEffect(_)));
    if has_corruption && inventory.permit_quarantine {
        RecoveryDisposition::QuarantineRequired
    } else if has_uncertain && inventory.permit_repair {
        RecoveryDisposition::RepairRequired
    } else {
        RecoveryDisposition::Deny
    }
}
