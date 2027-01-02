use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn observations_by_case(
    observations: &[ChaosOperationSighting],
) -> alloc::collections::BTreeMap<String, &ChaosOperationSighting> {
    let mut by_case = alloc::collections::BTreeMap::new();
    for observation in observations {
        by_case.entry(observation.case_id.clone()).or_insert(observation);
    }
    by_case
}

// r[impl molten.world_faults.recovery]
pub fn compare_chaos_observation(case: &ChaosCase, observation: &ChaosOperationSighting) -> ChaosConformanceResult {
    compare_case(case, Some(observation))
}

pub(super) fn compare_case(case: &ChaosCase, observation: Option<&ChaosOperationSighting>) -> ChaosConformanceResult {
    let is_observation_missing = observation.is_none();
    let observation = observation.cloned().unwrap_or_else(|| missing_observation(case));
    let mut diagnostics = Vec::with_capacity(REQUIRED_FAULT_PHASE_COUNT);
    if is_observation_missing {
        diagnostics.push(ChaosError::ObservationMissing(case.case_id.clone()));
    }
    if observation.case_id != case.case_id || observation.operation_id != case.operation_id {
        diagnostics.push(ChaosError::ObservationOperationMismatch(case.case_id.clone()));
    }
    if observation.phase != case.phase {
        diagnostics.push(ChaosError::ObservationPhaseMismatch(case.case_id.clone()));
    }
    if observation.owner_decision != case.expected_decision {
        diagnostics.push(ChaosError::OwnerDecisionMismatch {
            case_id: case.case_id.clone(),
            expected: case.expected_decision,
            actual: observation.owner_decision,
        });
    }
    validate_conservative_observation(case, &observation, &mut diagnostics);
    diagnostics.sort();
    diagnostics.dedup();
    debug_assert!(diagnostics.windows(2).all(|pair| pair[0] < pair[1]));
    debug_assert!(!is_observation_missing || !diagnostics.is_empty());
    ChaosConformanceResult {
        case_id: case.case_id.clone(),
        mutation: case.mutation,
        phase: case.phase,
        expected_decision: case.expected_decision,
        observed_decision: observation.owner_decision,
        disposition: if diagnostics.is_empty() {
            ConformanceDisposition::Passed
        } else {
            ConformanceDisposition::Failed
        },
        observation,
        diagnostics,
    }
}

// r[impl molten.world_faults.verification]
fn validate_conservative_observation(
    case: &ChaosCase,
    observation: &ChaosOperationSighting,
    diagnostics: &mut Vec<ChaosError>,
) {
    let initial_len = diagnostics.len();
    let is_complete = observation.owner_decision == RecoveryClass::AlreadyComplete;
    if is_complete
        && (observation.read_back.status != DurableReadBackStatus::Applied
            || observation.read_back.state_ref.is_none()
            || observation.read_back.record_ref.is_none())
    {
        diagnostics.push(ChaosError::SuccessWithoutDurableReadBack(case.case_id.clone()));
    }
    if observation.submission == SubmissionSighting::PossiblySubmitted
        && observation.owner_decision == RecoveryClass::SafeToRetry
    {
        diagnostics.push(ChaosError::UnsafeRetryAfterPossibleSubmit(case.case_id.clone()));
    }
    if observation.read_back.status == DurableReadBackStatus::Missing && is_complete {
        diagnostics.push(ChaosError::MissingStateBecameSuccess(case.case_id.clone()));
    }
    if observation.read_back.status == DurableReadBackStatus::Corrupt
        && !matches!(observation.owner_decision, RecoveryClass::Corrupt | RecoveryClass::ManualReview)
    {
        diagnostics.push(ChaosError::CorruptStateMisclassified(case.case_id.clone()));
    }
    if observation.read_back.status == DurableReadBackStatus::Contradictory
        && !matches!(observation.owner_decision, RecoveryClass::Conflict | RecoveryClass::ManualReview)
    {
        diagnostics.push(ChaosError::ContradictoryStateMisclassified(case.case_id.clone()));
    }
    if observation.whole_store_rollback
        && !observation.read_back.independent_witness
        && !matches!(observation.owner_decision, RecoveryClass::Uncertain | RecoveryClass::ManualReview)
    {
        diagnostics.push(ChaosError::LocalRollbackDetectionOverclaim(case.case_id.clone()));
    }
    let is_cleanup_facts_complete = is_complete
        && observation.read_back.status == DurableReadBackStatus::Applied
        && observation.read_back.independent_witness;
    if observation.cleanup_authorized && !is_cleanup_facts_complete {
        diagnostics.push(ChaosError::UnsafeCleanupAuthority(case.case_id.clone()));
    }
    debug_assert!(diagnostics.len() >= initial_len);
    debug_assert!(!observation.cleanup_authorized || is_cleanup_facts_complete || diagnostics.len() > initial_len);
}

fn missing_observation(case: &ChaosCase) -> ChaosOperationSighting {
    ChaosOperationSighting {
        case_id: case.case_id.clone(),
        operation_id: case.operation_id.clone(),
        phase: case.phase,
        submission: SubmissionSighting::NotSubmitted,
        response: ResponseSighting::NotExpected,
        read_back: DurableReadBack {
            status: DurableReadBackStatus::Missing,
            state_ref: None,
            record_ref: None,
            observed_generation: None,
            independent_witness: false,
        },
        owner_decision: RecoveryClass::ManualReview,
        whole_store_rollback: false,
        cleanup_authorized: false,
    }
}
