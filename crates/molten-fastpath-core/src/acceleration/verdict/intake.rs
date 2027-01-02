//! The benchmark verdict input, read from a canonical benchmark evidence record.
//!
//! The record's own labels carry through: its threshold status and environment class become the
//! verdict's, its scope's environment ref is the environment the runs measured, and only a benefit
//! verdict meets the benefit threshold. A loopback non-claim record therefore always denies with
//! `BenchmarkThresholdsUnaccepted`, `BenchmarkLoopback`, `BenchmarkRegression`, and
//! `BenchmarkNoBenefit`, whatever its measurements.

type Ledger = crate::acceleration::ledger::BenchmarkVerdict;
type Outcome = super::ThresholdOutcome;

/// References identifying the benchmark evidence record and the descriptor it applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchmarkInputRefs<'a> {
    pub record_ref: &'a str,
    pub descriptor_ref: &'a str,
}

/// The verdict input of the benchmark record `record` (whose canonical ref is `refs.record_ref`)
/// for the descriptor `refs.descriptor_ref`; none for a record of another payload.
// r[impl molten.consensus.fast_path_acceleration.production_admission]
pub fn benchmark_input(
    record: &crate::acceleration::ledger::EvidenceRecord,
    refs: BenchmarkInputRefs<'_>,
) -> Option<super::BenchmarkDecision> {
    let crate::acceleration::ledger::EvidencePayload::Benchmark(benchmark) = &record.payload else {
        return None;
    };
    let (non_regression, benefit) = match benchmark.verdict {
        Ledger::Benefit => (Outcome::Met, Outcome::Met),
        Ledger::NonRegression => (Outcome::Met, Outcome::Missed),
        Ledger::Regression | Ledger::Inconclusive => (Outcome::Missed, Outcome::Missed),
    };
    if benefit == Outcome::Met {
        debug_assert_eq!(non_regression, Outcome::Met);
    }
    debug_assert_eq!(benchmark.verdict == Ledger::Benefit, benefit == Outcome::Met);
    Some(super::BenchmarkDecision {
        verdict_ref: alloc::string::String::from(refs.record_ref),
        descriptor_ref: alloc::string::String::from(refs.descriptor_ref),
        environment_ref: record.scope.environment_ref.clone(),
        thresholds_ref: benchmark.thresholds_ref.clone(),
        non_regression,
        benefit,
        thresholds: benchmark.thresholds,
        environment: benchmark.environment,
    })
}
