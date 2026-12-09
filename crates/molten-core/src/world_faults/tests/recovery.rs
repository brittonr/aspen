use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.world_faults.verification]
#[test]
fn owner_recovery_fixtures_cover_complete_retry_superseded_conflict_and_manual_review() {
    let profile = standard_world_fault_profile(TEST_SOURCE_REVISION).expect("fault profile");
    let template = profile
        .cases
        .iter()
        .find(|case| case.mutation == WorldMutationKind::Head)
        .expect("head case")
        .clone();
    for (decision, status, submission) in [
        (
            RecoveryClass::AlreadyComplete,
            DurableReadBackStatus::Applied,
            SubmissionObservation::DurablySubmitted,
        ),
        (RecoveryClass::SafeToRetry, DurableReadBackStatus::Prior, SubmissionObservation::NotSubmitted),
        (RecoveryClass::Superseded, DurableReadBackStatus::Prior, SubmissionObservation::PossiblySubmitted),
        (
            RecoveryClass::Conflict,
            DurableReadBackStatus::Contradictory,
            SubmissionObservation::PossiblySubmitted,
        ),
        (
            RecoveryClass::ManualReview,
            DurableReadBackStatus::Missing,
            SubmissionObservation::PossiblySubmitted,
        ),
    ] {
        let mut case = template.clone();
        case.expected_decision = decision;
        let is_complete = decision == RecoveryClass::AlreadyComplete;
        let observation = WorldOperationObservation {
            case_id: case.case_id.clone(),
            operation_id: case.operation_id.clone(),
            phase: case.phase,
            submission,
            response: ResponseObservation::NotExpected,
            read_back: DurableReadBack {
                status,
                state_ref: if status == DurableReadBackStatus::Missing {
                    None
                } else {
                    Some(reference("recovery-state"))
                },
                record_ref: if is_complete {
                    Some(reference("recovery-record"))
                } else {
                    None
                },
                observed_generation: if status == DurableReadBackStatus::Missing {
                    None
                } else {
                    Some(case.expected_generation)
                },
                independent_witness: false,
            },
            owner_decision: decision,
            whole_store_rollback: false,
            cleanup_authorized: false,
        };
        let result = compare_world_fault_observation(&case, &observation);
        assert_eq!(result.disposition, ConformanceDisposition::Passed, "{decision:?}");
    }
}

// r[verify molten.world_faults.verification]
#[test]
fn torn_duplicate_stale_missing_corrupt_cleanup_and_contradictory_fixtures_fail_closed() {
    let profile = standard_world_fault_profile(TEST_SOURCE_REVISION).expect("fault profile");
    let case = profile
        .cases
        .iter()
        .find(|case| case.mutation == WorldMutationKind::GarbageCollection && case.phase == FaultPhase::Uninterrupted)
        .expect("garbage-collection case")
        .clone();
    let mut torn = passing_observation(&case);
    torn.read_back.record_ref = None;
    assert_eq!(compare_world_fault_observation(&case, &torn).disposition, ConformanceDisposition::Failed);

    let mut duplicate_or_uncertain = passing_observation(&case);
    duplicate_or_uncertain.submission = SubmissionObservation::PossiblySubmitted;
    duplicate_or_uncertain.owner_decision = RecoveryClass::SafeToRetry;
    assert_eq!(
        compare_world_fault_observation(&case, &duplicate_or_uncertain).disposition,
        ConformanceDisposition::Failed
    );

    let mut stale = passing_observation(&case);
    stale.owner_decision = RecoveryClass::Superseded;
    assert_eq!(compare_world_fault_observation(&case, &stale).disposition, ConformanceDisposition::Failed);

    let mut missing = passing_observation(&case);
    missing.read_back.status = DurableReadBackStatus::Missing;
    assert_eq!(compare_world_fault_observation(&case, &missing).disposition, ConformanceDisposition::Failed);

    let mut corrupt = passing_observation(&case);
    corrupt.read_back.status = DurableReadBackStatus::Corrupt;
    assert_eq!(compare_world_fault_observation(&case, &corrupt).disposition, ConformanceDisposition::Failed);

    let mut cleanup = passing_observation(&case);
    cleanup.cleanup_authorized = true;
    assert_eq!(compare_world_fault_observation(&case, &cleanup).disposition, ConformanceDisposition::Failed);

    let mut contradictory = passing_observation(&case);
    contradictory.read_back.status = DurableReadBackStatus::Contradictory;
    assert_eq!(compare_world_fault_observation(&case, &contradictory).disposition, ConformanceDisposition::Failed);
}

// r[verify molten.world_faults.recovery]
#[test]
fn transactional_reconciliation_decisions_map_without_a_test_owned_state_machine() {
    let binding = transactional_binding();
    let unknown = transactional_reconciliation_core::classify_commit(
        binding,
        transactional_reconciliation_core::CommitObservation::OutcomeUnknown,
    );
    assert_eq!(classify_transactional_recovery(unknown), RecoveryClass::Uncertain);
    let missing = transactional_reconciliation_core::reconcile_read_back(
        unknown,
        transactional_reconciliation_core::ReadBackObservation::Missing,
    )
    .expect("missing read-back classification");
    assert_eq!(classify_transactional_recovery(missing), RecoveryClass::ManualReview);
    let applied = transactional_reconciliation_core::classify_commit(
        binding,
        transactional_reconciliation_core::CommitObservation::Applied(binding),
    );
    assert_eq!(classify_transactional_recovery(applied), RecoveryClass::AlreadyComplete);
}

struct TestBlake3;

impl transactional_reconciliation_core::Blake3IdentityDeriver for TestBlake3 {
    fn derive_identity(
        &self,
        framed_bytes: &[u8],
    ) -> Result<transactional_reconciliation_core::Identity, transactional_reconciliation_core::CoreError> {
        transactional_reconciliation_core::Identity::new(*blake3::hash(framed_bytes).as_bytes())
    }
}

fn transactional_identity(
    byte: u8,
) -> Result<transactional_reconciliation_core::Identity, transactional_reconciliation_core::CoreError> {
    transactional_reconciliation_core::Identity::new([byte; TEST_DIGEST_BYTES])
}

fn transactional_binding() -> transactional_reconciliation_core::PersistenceBinding {
    let desired = transactional_identity(TEST_IDENTITY_BYTE).expect("desired identity");
    let policy = transactional_identity(TEST_SECOND_IDENTITY_BYTE).expect("policy identity");
    let operation = transactional_reconciliation_core::OperationDraft::new(
        transactional_identity(TEST_THIRD_IDENTITY_BYTE).expect("operation identity"),
        transactional_identity(TEST_FOURTH_IDENTITY_BYTE).expect("idempotency identity"),
        transactional_reconciliation_core::Generation::observed(TEST_GENERATION),
        transactional_identity(TEST_FIFTH_IDENTITY_BYTE).expect("operation content identity"),
    );
    let plan = transactional_reconciliation_core::build_plan(
        &TestBlake3,
        transactional_reconciliation_core::Limits::new(
            transactional_reconciliation_core::Bound::new(TEST_OPERATION_BOUND).expect("operation bound"),
            transactional_reconciliation_core::Bound::new(TEST_PREREQUISITE_BOUND).expect("prerequisite bound"),
        ),
        transactional_reconciliation_core::PlanningInput::new(
            transactional_reconciliation_core::Revision::observed(TEST_REVISION),
            desired,
            policy,
            Vec::new(),
            vec![operation],
        ),
    )
    .expect("transactional plan");
    let current = transactional_reconciliation_core::CurrentFacts::new(
        transactional_reconciliation_core::Revision::observed(TEST_REVISION),
        desired,
        policy,
        Vec::new(),
    );
    let operation_identity = plan.operations()[0].idempotency_identity();
    let reservation = transactional_reconciliation_core::reserve_attempt(
        &plan,
        operation_identity,
        transactional_identity(TEST_SIXTH_IDENTITY_BYTE).expect("attempt identity"),
    )
    .expect("attempt reservation");
    let publication =
        transactional_reconciliation_core::plan_publication(&plan, &current, desired).expect("publication intent");
    transactional_reconciliation_core::PersistenceBinding::new(publication, reservation, desired)
        .expect("persistence binding")
}
