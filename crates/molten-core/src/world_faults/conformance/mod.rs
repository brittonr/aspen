#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod comparison;
mod receipt;

pub use comparison::compare_chaos_observation;
pub use receipt::validate_chaos_voucher;

use super::*;

pub(super) const PHYSICAL_FAILURE_PROFILE_CASE: &str = "physical-power-loss-profile";

// r[impl molten.world_faults.recovery]
pub fn classify_transactional_recovery(
    decision: transactional_reconciliation_core::PersistenceDecision,
) -> RecoveryClass {
    match (decision.state(), decision.quarantine()) {
        (
            transactional_reconciliation_core::PersistenceState::Published,
            transactional_reconciliation_core::QuarantineStatus::Clear,
        ) => RecoveryClass::AlreadyComplete,
        (
            transactional_reconciliation_core::PersistenceState::NotPublished,
            transactional_reconciliation_core::QuarantineStatus::Clear,
        ) => RecoveryClass::SafeToRetry,
        (transactional_reconciliation_core::PersistenceState::Conflicting, _) => RecoveryClass::Conflict,
        (
            transactional_reconciliation_core::PersistenceState::PublicationUnknown,
            transactional_reconciliation_core::QuarantineStatus::Quarantined(
                transactional_reconciliation_core::QuarantineReason::Corrupt,
            ),
        ) => RecoveryClass::Corrupt,
        (
            transactional_reconciliation_core::PersistenceState::PublicationUnknown,
            transactional_reconciliation_core::QuarantineStatus::Quarantined(
                transactional_reconciliation_core::QuarantineReason::Inconsistent,
            ),
        ) => RecoveryClass::Conflict,
        (
            transactional_reconciliation_core::PersistenceState::PublicationUnknown,
            transactional_reconciliation_core::QuarantineStatus::Quarantined(
                transactional_reconciliation_core::QuarantineReason::CommitOutcomeUnknown,
            ),
        ) => RecoveryClass::Uncertain,
        (
            transactional_reconciliation_core::PersistenceState::PublicationUnknown,
            transactional_reconciliation_core::QuarantineStatus::Quarantined(
                transactional_reconciliation_core::QuarantineReason::RepairReported
                | transactional_reconciliation_core::QuarantineReason::Missing,
            ),
        ) => RecoveryClass::ManualReview,
        (
            transactional_reconciliation_core::PersistenceState::PublicationUnknown,
            transactional_reconciliation_core::QuarantineStatus::Clear,
        )
        | (
            transactional_reconciliation_core::PersistenceState::NotPublished
            | transactional_reconciliation_core::PersistenceState::Published,
            transactional_reconciliation_core::QuarantineStatus::Quarantined(_),
        ) => RecoveryClass::ManualReview,
    }
}

// r[impl molten.world_faults.receipt]
pub fn build_chaos_compliance_receipt(
    inventory: &ChaosMutationInventory,
    profile: &ChaosSpec,
    observations: &[ChaosOperationSighting],
    schedule_results: Vec<ConcurrentScheduleResult>,
    subscriber_observation: Option<CommittedSubscriberSighting>,
) -> Result<ChaosConformanceReceipt, Vec<ChaosError>> {
    let inventory_ref = validate_receipt_inputs(inventory, profile, observations)?;
    let profile_ref = identify_chaos_profile(profile)?;
    let (results, unsupported_rows) = evaluate_profile_cases(inventory, profile, observations)?;
    let normalized_schedule_results = normalize_schedule_results(profile, schedule_results);
    let subscriber = evaluate_committed_listener(&profile.subscriber, subscriber_observation);
    let is_failed = results.iter().any(|result| result.disposition == ConformanceDisposition::Failed)
        || normalized_schedule_results
            .iter()
            .any(|result| result.disposition == ConformanceDisposition::Failed)
        || subscriber.disposition == ConformanceDisposition::Failed;
    let schedule_refs = profile
        .schedules
        .iter()
        .map(identify_concurrent_schedule)
        .collect::<Result<Vec<_>, Vec<ChaosError>>>()?;
    let receipt = ChaosConformanceReceipt {
        schema: WORLD_FAULT_RECEIPT_SCHEMA,
        source_revision: profile.source_revision.clone(),
        inventory_ref,
        profile_ref,
        adapter_refs: profile.adapters.iter().map(|adapter| adapter.implementation_ref.clone()).collect(),
        schedule_refs,
        limits: profile.limits,
        results,
        schedules: normalized_schedule_results,
        subscriber,
        unsupported_rows,
        decision: if is_failed {
            ConformanceDisposition::Failed
        } else {
            ConformanceDisposition::Passed
        },
        mutation_authorized_by_evidence: false,
        cleanup_authorized_by_evidence: false,
        non_claims: REQUIRED_WORLD_FAULT_NON_CLAIMS.to_vec(),
    };
    debug_assert!(!receipt.mutation_authorized_by_evidence && !receipt.cleanup_authorized_by_evidence);
    debug_assert_eq!(receipt.schedule_refs.len(), profile.schedules.len());
    let issues = validate_chaos_voucher(&receipt, profile);
    if issues.is_empty() { Ok(receipt) } else { Err(issues) }
}

fn validate_receipt_inputs(
    inventory: &ChaosMutationInventory,
    profile: &ChaosSpec,
    observations: &[ChaosOperationSighting],
) -> Result<String, Vec<ChaosError>> {
    let mut structural = validate_chaos_mutation_manifest(inventory, &registered_chaos_mutation_names());
    structural.extend(validate_chaos_profile(profile));
    if observations.len() > profile.limits.max_observations {
        structural.push(ChaosError::BoundExceeded {
            field: "observations",
            actual: observations.len(),
            maximum: profile.limits.max_observations,
        });
    }
    let mut observed_case_ids = alloc::collections::BTreeSet::new();
    for observation in observations {
        if !observed_case_ids.insert(observation.case_id.as_str()) {
            structural.push(ChaosError::DuplicateObservation(observation.case_id.clone()));
        }
    }
    let inventory_ref = identify_chaos_mutation_inventory(inventory)?;
    if inventory_ref != profile.inventory_ref {
        structural.push(ChaosError::MalformedReference {
            field: "profile-inventory-ref",
            value: profile.inventory_ref.clone(),
        });
    }
    if !structural.is_empty() {
        structural.sort();
        structural.dedup();
        return Err(structural);
    }
    debug_assert_eq!(inventory_ref, profile.inventory_ref);
    debug_assert!(observations.len() <= profile.limits.max_observations);
    Ok(inventory_ref)
}

fn evaluate_profile_cases(
    inventory: &ChaosMutationInventory,
    profile: &ChaosSpec,
    observations: &[ChaosOperationSighting],
) -> Result<(Vec<ChaosConformanceResult>, Vec<UnsupportedConformanceRow>), Vec<ChaosError>> {
    let observations = comparison::observations_by_case(observations);
    let rows = inventory.rows.iter().map(|row| (row.mutation, row)).collect::<alloc::collections::BTreeMap<_, _>>();
    let mut results = Vec::with_capacity(profile.cases.len());
    let mut unsupported_rows = Vec::with_capacity(profile.limits.max_unsupported_rows);
    for case in &profile.cases {
        let Some(row) = rows.get(&case.mutation) else {
            return Err(vec![ChaosError::MissingMutation(case.mutation)]);
        };
        if row.support == TamperSupport::UnsupportedIndependentWitness {
            unsupported_rows.push(UnsupportedConformanceRow {
                mutation: case.mutation,
                case_id: case.case_id.clone(),
                reason: UnsupportedReason::IndependentWitnessOwnerUnavailable,
            });
            continue;
        }
        results.push(comparison::compare_case(case, observations.get(&case.case_id).copied()));
    }
    unsupported_rows.push(UnsupportedConformanceRow {
        mutation: ChaosTamperKind::Capture,
        case_id: PHYSICAL_FAILURE_PROFILE_CASE.to_string(),
        reason: UnsupportedReason::PhysicalFailureProfileNotExercised,
    });
    debug_assert!(!unsupported_rows.is_empty());
    debug_assert_eq!(results.len().saturating_add(unsupported_rows.len()), profile.cases.len().saturating_add(1));
    Ok((results, unsupported_rows))
}

fn normalize_schedule_results(
    profile: &ChaosSpec,
    mut schedule_results: Vec<ConcurrentScheduleResult>,
) -> Vec<ConcurrentScheduleResult> {
    let expected_schedules = profile
        .schedules
        .iter()
        .map(|schedule| schedule.schedule_id.as_str())
        .collect::<alloc::collections::BTreeSet<_>>();
    let observed_schedules = schedule_results
        .iter()
        .map(|result| result.schedule_id.clone())
        .collect::<alloc::collections::BTreeSet<_>>();
    schedule_results.reserve(profile.schedules.len());
    for missing in expected_schedules.iter().filter(|schedule_id| !observed_schedules.contains(**schedule_id)) {
        let Some(schedule) = profile.schedules.iter().find(|schedule| schedule.schedule_id == *missing) else {
            continue;
        };
        schedule_results.push(missing_schedule_result(missing, schedule.mutation));
    }
    schedule_results.sort_by(|left, right| left.schedule_id.cmp(&right.schedule_id));
    debug_assert!(schedule_results.len() >= expected_schedules.len());
    debug_assert!(schedule_results.windows(2).all(|pair| pair[0].schedule_id <= pair[1].schedule_id));
    schedule_results
}

fn missing_schedule_result(schedule_id: &str, mutation: ChaosTamperKind) -> ConcurrentScheduleResult {
    let is_witness = mutation == ChaosTamperKind::Witness;
    ConcurrentScheduleResult {
        schedule_id: schedule_id.to_string(),
        observations: Vec::new(),
        scheduler_choices: Vec::new(),
        disposition: if is_witness {
            ConformanceDisposition::Unsupported
        } else {
            ConformanceDisposition::Failed
        },
        diagnostics: if is_witness {
            Vec::new()
        } else {
            vec![ChaosError::ConcurrentObservationMissing(schedule_id.to_string())]
        },
    }
}
