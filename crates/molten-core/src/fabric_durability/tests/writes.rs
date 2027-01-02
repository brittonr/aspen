use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_durability.port_contracts]
#[test]
fn profile_and_namespace_require_complete_bounded_contracts() {
    let live = profile(DurableAdapterKind::LiveRedb);
    assert!(validate_namespace_descriptor(&live, &descriptor()).is_ok());

    let mut invalid = live;
    invalid.non_claims.pop();
    invalid.max_batch_operations = 0;
    let issues = validate_durable_profile(&invalid).expect_err("invalid profile must deny");
    assert!(issues.iter().any(|issue| matches!(issue, DurabilityIssue::MissingNonClaim(_))));
    assert!(issues.contains(&DurabilityIssue::ZeroLimit("max-batch-operations")));
}

// r[verify molten.fabric_durability.durable_log]
// r[verify molten.fabric_durability.live_sim_parity]
#[test]
fn buffered_append_requires_flush_and_simulated_crash_loses_only_buffered_records() {
    let profile = profile(DurableAdapterKind::DeterministicSimulation);
    let buffered =
        append_log(&profile, &state(), &append_request(FIRST_SEQUENCE, DurabilityLevel::Buffered, VALUE_REF))
            .expect("buffered append");
    assert_eq!(buffered.outcome, MutationOutcome::Buffered);
    assert_eq!(buffered.next.buffered_log.len(), 1);
    assert!(buffered.next.durable_log.is_empty());

    let crashed = simulate_process_crash(&buffered.next);
    assert!(crashed.next.buffered_log.is_empty());
    assert!(crashed.next.durable_log.is_empty());
    assert!(crashed.reconciliation_required);

    let flushed =
        flush_log(&profile, &buffered.next, GENERATION, DurabilityLevel::ProcessLoss).expect("flush buffered record");
    let after_crash = simulate_process_crash(&flushed.next);
    assert_eq!(after_crash.next.durable_log.len(), 1);
    assert_eq!(after_crash.next.durable_log[0].sequence, FIRST_SEQUENCE);
}

// r[verify molten.fabric_durability.durable_log]
#[test]
fn log_rejects_stale_generation_sequence_drift_and_unauthorized_truncation() {
    let profile = profile(DurableAdapterKind::DeterministicSimulation);
    let first =
        append_log(&profile, &state(), &append_request(FIRST_SEQUENCE, DurabilityLevel::ProcessLoss, VALUE_REF))
            .expect("first append");
    let mut stale = append_request(FIRST_SEQUENCE, DurabilityLevel::ProcessLoss, OTHER_VALUE_REF);
    stale.generation = STALE_GENERATION;
    let issues = append_log(&profile, &first.next, &stale).expect_err("stale and duplicate sequence must deny");
    assert!(issues.iter().any(|issue| matches!(issue, DurabilityIssue::GenerationMismatch { .. })));
    assert!(issues.iter().any(|issue| matches!(issue, DurabilityIssue::SequenceMismatch { .. })));
    assert!(
        truncate_log(&profile, &first.next, LogTruncationInput {
            generation: GENERATION,
            retain_from_sequence: SECOND_SEQUENCE,
            authority_ref: None
        })
        .is_err()
    );
    assert!(
        truncate_log(&profile, &first.next, LogTruncationInput {
            generation: GENERATION,
            retain_from_sequence: SECOND_SEQUENCE,
            authority_ref: Some(AUTHORITY_REF),
        })
        .is_ok()
    );
}

// r[verify molten.fabric_durability.ordered_store]
// r[verify molten.fabric_durability.atomic_batch]
#[test]
fn ordered_batch_is_atomic_ordered_and_preconditioned() {
    let profile = profile(DurableAdapterKind::DeterministicSimulation);
    let request = AtomicBatchRequest {
        domain: descriptor().atomicity_domain,
        generation: GENERATION,
        mutations: vec![
            OrderedMutation::Put {
                key: b"b".to_vec(),
                value: b"second".to_vec(),
                value_ref: OTHER_VALUE_REF.to_string(),
                precondition: ValuePrecondition::Missing,
            },
            OrderedMutation::Put {
                key: b"a".to_vec(),
                value: b"first".to_vec(),
                value_ref: VALUE_REF.to_string(),
                precondition: ValuePrecondition::Missing,
            },
        ],
        durability: DurabilityLevel::ProcessLoss,
    };
    let transition = apply_atomic_batch(&profile, &state(), &request).expect("atomic batch");
    let page = scan_ordered(&transition.next, &OrderedScanRequest {
        start_inclusive: None,
        end_exclusive: None,
        max_entries: PROFILE_LIMIT,
    })
    .expect("ordered scan");
    assert_eq!(page.entries.iter().map(|entry| entry.0.clone()).collect::<Vec<_>>(), vec![
        b"a".to_vec(),
        b"b".to_vec()
    ]);

    let mut denied = request;
    denied.mutations[0] = OrderedMutation::Delete {
        key: b"b".to_vec(),
        precondition: ValuePrecondition::Version(STALE_GENERATION),
    };
    assert!(apply_atomic_batch(&profile, &transition.next, &denied).is_err());
    assert_eq!(transition.next.ordered.len(), EXPECTED_ORDERED_ENTRY_COUNT);
}

// r[verify molten.fabric_durability.atomic_batch]
#[test]
fn batch_rejects_cross_adapter_domain_before_mutation() {
    let profile = profile(DurableAdapterKind::DeterministicSimulation);
    let mut domain = descriptor().atomicity_domain;
    domain.adapter_id = "adapter-b".to_string();
    let request = AtomicBatchRequest {
        domain,
        generation: GENERATION,
        mutations: vec![OrderedMutation::Put {
            key: b"key".to_vec(),
            value: b"value".to_vec(),
            value_ref: VALUE_REF.to_string(),
            precondition: ValuePrecondition::Any,
        }],
        durability: DurabilityLevel::ProcessLoss,
    };
    let issues = apply_atomic_batch(&profile, &state(), &request).expect_err("cross-adapter batch must deny");
    assert!(issues.contains(&DurabilityIssue::CrossAdapterBatch));
    assert!(state().ordered.is_empty());
}
