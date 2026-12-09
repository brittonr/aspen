use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_durability.snapshot_recovery]
#[test]
fn snapshot_recovery_admits_valid_state_and_quarantines_corruption() {
    let profile = profile(DurableAdapterKind::DeterministicSimulation);
    let logged =
        append_log(&profile, &state(), &append_request(FIRST_SEQUENCE, DurabilityLevel::ProcessLoss, VALUE_REF))
            .expect("durable log");
    let snapshotted = create_snapshot(&profile, &logged.next, &SnapshotRequest {
        kind: SnapshotKind::Checkpoint,
        generation: GENERATION,
        snapshot_ref: SNAPSHOT_REF.to_string(),
        content_ref: VALUE_REF.to_string(),
        ordered_state_ref: ORDERED_REF.to_string(),
        covered_log_sequence: Some(FIRST_SEQUENCE),
        durability: DurabilityLevel::ProcessLoss,
    })
    .expect("snapshot");
    let inventory = RecoveryInventory {
        active_generation: GENERATION,
        expected_schema_ref: VALUE_SCHEMA_REF.to_string(),
        permit_repair: false,
        permit_quarantine: true,
    };
    assert_eq!(evaluate_recovery(&snapshotted.next, &inventory).disposition, RecoveryDisposition::Admit);
    let corrupt = mark_snapshot_corrupt(&snapshotted.next, SNAPSHOT_REF).expect("mark corruption");
    assert_eq!(evaluate_recovery(&corrupt, &inventory).disposition, RecoveryDisposition::QuarantineRequired);
}

// r[verify molten.fabric_durability.effect_transaction]
// r[verify molten.fabric_durability.uncertain_outcomes]
#[test]
fn effect_transactions_are_idempotent_and_uncertainty_requires_reconciliation() {
    let profile = profile(DurableAdapterKind::DeterministicSimulation);
    let reserved = apply_effect_transaction(&profile, &state(), &EffectTransactionCommand::Reserve {
        transaction_id: "effect-a".to_string(),
        generation: GENERATION,
        operation_ref: OPERATION_REF.to_string(),
        expires_at_tick: Some(EXPIRY_TICK),
        profile: EffectTransactionProfile {
            durable_reservation: true,
            exclusive: true,
            expiring: true,
            idempotent_commit: true,
            compensating_abort: false,
        },
    })
    .expect("reserve effect");
    let uncertain = apply_effect_transaction(&profile, &reserved.next, &EffectTransactionCommand::MarkUncertain {
        transaction_id: "effect-a".to_string(),
        generation: GENERATION,
    })
    .expect("mark uncertain");
    assert_eq!(uncertain.outcome, MutationOutcome::Uncertain);
    assert!(uncertain.reconciliation_required);
    assert!(
        apply_effect_transaction(&profile, &uncertain.next, &EffectTransactionCommand::Commit {
            transaction_id: "effect-a".to_string(),
            generation: GENERATION,
        })
        .is_err()
    );
    let reconciled = apply_effect_transaction(&profile, &uncertain.next, &EffectTransactionCommand::Reconcile {
        transaction_id: "effect-a".to_string(),
        generation: GENERATION,
        committed: true,
    })
    .expect("reconcile effect");
    let duplicate = apply_effect_transaction(&profile, &reconciled.next, &EffectTransactionCommand::Reconcile {
        transaction_id: "effect-a".to_string(),
        generation: GENERATION,
        committed: true,
    })
    .expect("idempotent terminal replay");
    assert_eq!(duplicate.outcome, MutationOutcome::DuplicateTerminal);
}

// r[verify molten.fabric_durability.final_validation]
#[test]
fn recovery_denies_stale_generation_schema_drift_and_unresolved_effects() {
    let profile = profile(DurableAdapterKind::DeterministicSimulation);
    let reserved = apply_effect_transaction(&profile, &state(), &EffectTransactionCommand::Reserve {
        transaction_id: "effect-b".to_string(),
        generation: GENERATION,
        operation_ref: OPERATION_REF.to_string(),
        expires_at_tick: None,
        profile: EffectTransactionProfile {
            durable_reservation: true,
            exclusive: false,
            expiring: false,
            idempotent_commit: false,
            compensating_abort: true,
        },
    })
    .expect("reserve effect");
    let decision = evaluate_recovery(&reserved.next, &RecoveryInventory {
        active_generation: STALE_GENERATION,
        expected_schema_ref: OTHER_VALUE_REF.to_string(),
        permit_repair: false,
        permit_quarantine: false,
    });
    assert_eq!(decision.disposition, RecoveryDisposition::Deny);
    assert!(decision.unresolved_effect_count > 0);
    assert!(decision.diagnostics.iter().any(|issue| matches!(issue, DurabilityIssue::StaleGeneration { .. })));
    assert!(decision.diagnostics.iter().any(|issue| matches!(issue, DurabilityIssue::UnresolvedEffect(_))));
}
