//! The benchmark verdict as a production input (task 16 shape). A canonical loopback benchmark
//! record feeds the verdict with its unaccepted threshold set and loopback environment, so it
//! denies with those typed reasons; so do a missing operator approval (H3) and a missing base
//! production receipt (H1). Only the synthetic, test-only cohort ever admits.

type Issue = crate::acceleration::verdict::ProductionIssue;
type Decision = crate::acceleration::verdict::ProductionDecision;
type Admission = crate::acceleration::warrant::BaseProductionAdmission;
type Outcome = crate::acceleration::verdict::ThresholdOutcome;
type Payload = crate::acceleration::ledger::EvidencePayload;
type Finding = crate::acceleration::ledger::BenchmarkVerdict;

const RECORD_REF: &str = "blake3:loopback-benchmark-record";

const INPUT_REFS: crate::acceleration::verdict::BenchmarkInputRefs<'static> =
    crate::acceleration::verdict::BenchmarkInputRefs {
        record_ref: RECORD_REF,
        descriptor_ref: super::DESCRIPTOR_REF,
    };

fn loopback_record() -> crate::acceleration::ledger::EvidenceRecord {
    super::super::ledger::fixtures::record(Payload::Benchmark(super::super::ledger::fixtures::benchmark()))
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn a_loopback_benchmark_record_becomes_an_unaccepted_loopback_production_input() {
    let record = loopback_record();
    assert_eq!(record.validate(&super::super::ledger::fixtures::resources()), Vec::new());
    let input = crate::acceleration::verdict::benchmark_input(&record, INPUT_REFS)
        .expect("a benchmark record is a verdict input");
    assert_eq!(input, crate::acceleration::verdict::BenchmarkDecision {
        verdict_ref: RECORD_REF.to_owned(),
        descriptor_ref: super::DESCRIPTOR_REF.to_owned(),
        environment_ref: crate::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT.to_owned(),
        thresholds_ref: "loopback-thresholds-v1".to_owned(),
        non_regression: Outcome::Missed,
        benefit: Outcome::Missed,
        thresholds: crate::acceleration::ledger::ThresholdStatus::Unaccepted,
        environment: crate::acceleration::ledger::BenchmarkEnvironment::Loopback,
    });
    let other =
        super::super::ledger::fixtures::record(Payload::Rollback(crate::acceleration::ledger::RollbackEvidence {
            rollback_posture_ref: "disable-acceleration-v1".to_owned(),
            reason_ref: "blake3:operator-rollback".to_owned(),
            from: crate::acceleration::blueprint::EnablementPosture::Enabled,
            to: crate::acceleration::blueprint::EnablementPosture::Disabled,
        }));
    assert_eq!(crate::acceleration::verdict::benchmark_input(&other, INPUT_REFS), None);
}

/// Each verdict maps to the thresholds it can meet: only a benefit meets the benefit threshold.
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn only_a_measured_benefit_meets_the_benefit_threshold() {
    let cases = [
        (Finding::Benefit, (Outcome::Met, Outcome::Met)),
        (Finding::NonRegression, (Outcome::Met, Outcome::Missed)),
        (Finding::Regression, (Outcome::Missed, Outcome::Missed)),
        (Finding::Inconclusive, (Outcome::Missed, Outcome::Missed)),
    ];
    for (verdict, expected) in cases {
        let mut record = loopback_record();
        let Payload::Benchmark(benchmark) = &mut record.payload else {
            unreachable!("the fixture is a benchmark record");
        };
        benchmark.verdict = verdict;
        let input = crate::acceleration::verdict::benchmark_input(&record, INPUT_REFS)
            .expect("a benchmark record is a verdict input");
        assert_eq!((input.non_regression, input.benefit), expected, "{verdict:?}");
    }
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn unaccepted_thresholds_loopback_missing_approval_and_missing_base_receipt_each_deny() {
    super::synthetic::assert_denials(&[
        (
            |cohort| cohort.benchmark().thresholds = crate::acceleration::ledger::ThresholdStatus::Unaccepted,
            &[Issue::BenchmarkThresholdsUnaccepted],
        ),
        (
            |cohort| cohort.benchmark().environment = crate::acceleration::ledger::BenchmarkEnvironment::Loopback,
            &[Issue::BenchmarkLoopback],
        ),
        (|cohort| cohort.approval = None, &[Issue::ApprovalMissing]),
        (
            |cohort| {
                cohort.base = Admission::Denied(crate::acceleration::warrant::BaseProductionDenial::DecisionDenied)
            },
            &[Issue::BaseNotProductionAdmitted],
        ),
    ]);
}

/// The loopback record in place of the synthetic benchmark: every benchmark reason denies at once,
/// and it stays out of the production environment's scope.
// r[verify molten.consensus.fast_path_acceleration.production_admission]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn the_loopback_record_denies_an_otherwise_bound_cohort() {
    let mut cohort = super::Cohort::bound();
    cohort.benchmark = crate::acceleration::verdict::benchmark_input(&loopback_record(), INPUT_REFS);
    cohort.approval().policy_ref = "loopback-thresholds-v1".to_owned();
    cohort.rebind();
    assert_eq!(
        cohort.decide(),
        Decision::Denied(vec![
            Issue::BenchmarkOutOfScope,
            Issue::BenchmarkRegression,
            Issue::BenchmarkNoBenefit,
            Issue::BenchmarkThresholdsUnaccepted,
            Issue::BenchmarkLoopback,
        ])
    );
}

/// No benchmark record that offline validation accepts can admit production, whatever its verdict.
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[hegel::test(test_cases = 64)]
fn hegel_no_valid_benchmark_record_admits(tc: hegel::TestCase) {
    let verdicts = [
        Finding::Benefit,
        Finding::NonRegression,
        Finding::Regression,
        Finding::Inconclusive,
    ];
    let mut record = loopback_record();
    let Payload::Benchmark(benchmark) = &mut record.payload else {
        unreachable!("the fixture is a benchmark record");
    };
    let index = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(verdicts.len() - 1));
    benchmark.verdict = verdicts[index];
    if tc.draw(hegel::generators::booleans()) {
        benchmark.thresholds = crate::acceleration::ledger::ThresholdStatus::Accepted;
    }
    if tc.draw(hegel::generators::booleans()) {
        benchmark.environment = crate::acceleration::ledger::BenchmarkEnvironment::RttBound;
    }
    let is_valid = record.validate(&super::super::ledger::fixtures::resources()).is_empty();
    let mut cohort = super::Cohort::bound();
    record.scope.environment_ref = super::ENVIRONMENT.to_owned();
    cohort.benchmark = crate::acceleration::verdict::benchmark_input(&record, INPUT_REFS);
    cohort.approval().policy_ref = "loopback-thresholds-v1".to_owned();
    cohort.rebind();
    if is_valid {
        assert!(!matches!(cohort.decide(), Decision::Admitted(_)), "a valid benchmark record admitted production");
    }
}
