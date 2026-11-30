//! The acceleration's own production verdict. A fully bound synthetic cohort admits its exact
//! scope; each missing, mismatched, malformed, or expired input denies with its own reason. Every
//! input here is synthetic and test-only: no real environment is admitted.

mod experimental;
mod intake;
mod synthetic;

type Cohort = synthetic::Cohort;

const APPROVED_AT: u64 = synthetic::APPROVED_AT;
const DAY: u64 = synthetic::DAY;
const OTHER: &str = synthetic::OTHER;
const DESCRIPTOR_REF: &str = synthetic::DESCRIPTOR_REF;
const ENVIRONMENT: &str = synthetic::ENVIRONMENT;

type Issue = crate::acceleration::verdict::ProductionIssue;
type Class = crate::acceleration::verdict::ProductionEvidenceClass;
type Subject = crate::acceleration::verdict::ApprovalSubject;
type Decision = crate::acceleration::verdict::ProductionDecision;
type Admission = crate::acceleration::warrant::BaseProductionAdmission;
type Outcome = crate::acceleration::verdict::ThresholdOutcome;

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn a_fully_bound_synthetic_cohort_admits_its_exact_scope() {
    let Decision::Admitted(scope) = Cohort::bound().decide() else {
        panic!("a fully bound cohort must admit");
    };
    assert_eq!(*scope, crate::acceleration::verdict::AdmittedProductionScope {
        acceleration: super::fixtures::identity(),
        base: super::fixtures::base_identity(),
        descriptor_ref: DESCRIPTOR_REF.to_owned(),
        environment_ref: ENVIRONMENT.to_owned(),
        base_decision_ref: synthetic::receipt().decision_ref,
        approval_ref: "blake3:synthetic-operator-approval".to_owned(),
        rollback_ref: "disable-acceleration-v1".to_owned(),
        expires_at: APPROVED_AT + 30 * DAY,
    });
    let mut last_second = Cohort::bound();
    last_second.evaluated_at = Some(APPROVED_AT + 30 * DAY - 1);
    assert!(matches!(last_second.decide(), Decision::Admitted(_)));
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn missing_inputs_scope_and_base_deny() {
    synthetic::assert_denials(&[
        (
            |cohort| {
                cohort.base = Admission::Denied(crate::acceleration::warrant::BaseProductionDenial::DecisionDenied);
                cohort.evidence = None;
                cohort.benchmark = None;
                cohort.approval = None;
            },
            &[
                Issue::BaseNotProductionAdmitted,
                Issue::EvidenceMissing,
                Issue::BenchmarkVerdictMissing,
                Issue::ApprovalMissing,
            ],
        ),
        (|cohort| cohort.descriptor.environment.selection = crate::envelope::SelectionMode::Live, &[
            Issue::NotProductionSelection,
        ]),
        (|cohort| cohort.descriptor_ref = String::new(), &[
            Issue::EmptyDescriptorRef,
            Issue::BenchmarkOutOfScope,
            Issue::ApprovalMismatch(Subject::Descriptor),
        ]),
        (
            |cohort| synthetic::relocate(cohort, crate::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT),
            &[Issue::UndeclaredEnvironment],
        ),
        (|cohort| synthetic::relocate(cohort, " "), &[Issue::UndeclaredEnvironment]),
        (
            |cohort| {
                cohort.base = Admission::Receipted(crate::acceleration::warrant::BaseProductionReceipt {
                    decision_ref: String::new(),
                    ..synthetic::receipt()
                });
            },
            &[Issue::BaseReceiptMismatch],
        ),
        (
            |cohort| {
                cohort.base = Admission::Receipted(crate::acceleration::warrant::BaseProductionReceipt {
                    environment_ref: OTHER.to_owned(),
                    ..synthetic::receipt()
                });
            },
            &[Issue::BaseReceiptMismatch],
        ),
    ]);
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn incomplete_mismatched_or_unscoped_evidence_denies() {
    synthetic::assert_denials(&[
        (|cohort| _ = cohort.evidence().refs.remove(&Class::StaleEpochFencing), &[Issue::EvidenceIncomplete(
            Class::StaleEpochFencing,
        )]),
        (|cohort| _ = cohort.evidence().refs.insert(Class::SafeFallback, " ".to_owned()), &[
            Issue::EvidenceIncomplete(Class::SafeFallback),
        ]),
        (|cohort| _ = cohort.evidence().refs.insert(Class::HazardModel, OTHER.to_owned()), &[
            Issue::EvidenceMismatch(Class::HazardModel),
        ]),
        (|cohort| cohort.descriptor.evidence.simulation_ref = None, &[Issue::EvidenceMismatch(
            Class::Simulation,
        )]),
        (|cohort| _ = cohort.evidence().refs.insert(Class::ConflictDomain, OTHER.to_owned()), &[
            Issue::EvidenceMismatch(Class::ConflictDomain),
        ]),
        (|cohort| cohort.evidence().environment_ref = OTHER.to_owned(), &[Issue::EvidenceOutOfScope]),
        (
            |cohort| {
                cohort.evidence().failure_model_ref = String::new();
                cohort.approval().failure_model_ref = String::new();
            },
            &[Issue::FailureModelUndeclared],
        ),
    ]);
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn unmet_or_unaccepted_benchmarks_and_rollback_deny() {
    synthetic::assert_denials(&[
        (|cohort| cohort.benchmark().non_regression = Outcome::Missed, &[Issue::BenchmarkRegression]),
        (|cohort| cohort.benchmark().benefit = Outcome::Missed, &[Issue::BenchmarkNoBenefit]),
        (|cohort| cohort.benchmark().descriptor_ref = OTHER.to_owned(), &[Issue::BenchmarkOutOfScope]),
        (|cohort| cohort.benchmark().environment_ref = OTHER.to_owned(), &[Issue::BenchmarkOutOfScope]),
        (|cohort| cohort.benchmark().verdict_ref = String::new(), &[Issue::BenchmarkOutOfScope]),
        (|cohort| cohort.benchmark().thresholds_ref = OTHER.to_owned(), &[Issue::ApprovalMismatch(
            Subject::Thresholds,
        )]),
        (|cohort| cohort.rollback_ref = String::new(), &[Issue::RollbackUndeclared]),
        (|cohort| cohort.rollback_ref = OTHER.to_owned(), &[Issue::RollbackMismatch]),
    ]);
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn malformed_mismatched_or_expired_approvals_deny() {
    synthetic::assert_denials(&[
        (|cohort| cohort.approval().operator_id = String::new(), &[Issue::ApprovalMalformed]),
        (|cohort| cohort.approval().approval_ref = String::new(), &[Issue::ApprovalMalformed]),
        (|cohort| cohort.approval().expires_at = APPROVED_AT, &[
            Issue::ApprovalMalformed,
            Issue::ApprovalExpired,
        ]),
        (|cohort| cohort.approval().descriptor_ref = OTHER.to_owned(), &[Issue::ApprovalMismatch(
            Subject::Descriptor,
        )]),
        (|cohort| cohort.approval().environment = OTHER.to_owned(), &[Issue::ApprovalMismatch(
            Subject::Environment,
        )]),
        (|cohort| cohort.approval().failure_model_ref = OTHER.to_owned(), &[Issue::ApprovalMismatch(
            Subject::FailureModel,
        )]),
        (|cohort| cohort.approval().expires_at = APPROVED_AT + 30 * DAY + 1, &[Issue::ApprovalWindowExceeded]),
        (|cohort| cohort.evaluated_at = Some(APPROVED_AT - 1), &[Issue::ApprovalNotYetValid]),
        (|cohort| cohort.evaluated_at = Some(APPROVED_AT + 30 * DAY), &[Issue::ApprovalExpired]),
        (|cohort| cohort.evaluated_at = None, &[Issue::EvaluationTimeMissing]),
    ]);
    let mut extra = Cohort::bound();
    extra.approval().evidence_refs.push("blake3:zz-unpresented".to_owned());
    extra.approval().evidence_refs.sort();
    assert_eq!(extra.decide(), Decision::Denied(vec![Issue::ApprovalMismatch(Subject::ReviewedRefs)]));
    let mut unsorted = Cohort::bound();
    unsorted.approval().evidence_refs.reverse();
    assert_eq!(unsorted.decide(), Decision::Denied(vec![Issue::ApprovalMalformed]));
}

// r[verify molten.consensus.no_std_raft_and_reliability_kernels]
#[test]
fn production_reasons_name_their_family() {
    let issue = crate::acceleration::compose::CompatibilityIssue::AccelerationProduction(Issue::ApprovalMismatch(
        Subject::Thresholds,
    ));
    assert_eq!(
        crate::Rejection::from(issue).to_string(),
        "acceleration-compatibility:acceleration-production:approval-mismatch:Thresholds"
    );
    assert_eq!(
        Issue::EvidenceIncomplete(Class::OperatorRecovery).to_string(),
        "evidence-incomplete:OperatorRecovery"
    );
}

/// Dropping any one binding input denies; only the fully bound cohort admits.
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[hegel::test(test_cases = 64)]
fn hegel_every_binding_input_is_necessary(tc: hegel::TestCase) {
    let drops: [bool; 5] = core::array::from_fn(|_| tc.draw(hegel::generators::booleans()));
    let [base, evidence, benchmark, approval, time] = drops;
    let mut cohort = Cohort::bound();
    if base {
        cohort.base = Admission::Denied(crate::acceleration::warrant::BaseProductionDenial::DecisionReceiptUnavailable);
    }
    cohort.evidence = cohort.evidence.filter(|_| !evidence);
    cohort.benchmark = cohort.benchmark.filter(|_| !benchmark);
    cohort.approval = cohort.approval.filter(|_| !approval);
    cohort.evaluated_at = cohort.evaluated_at.filter(|_| !time);
    cohort.rebind();
    let is_admitted = matches!(cohort.decide(), Decision::Admitted(_));
    assert_eq!(is_admitted, drops.iter().all(|dropped| !dropped));
}
