//! The benchmark verdict input, read from a canonical benchmark evidence record.
//!
//! The record's own labels carry through: its threshold status and environment class become the
//! verdict's, its scope's environment ref is the environment the runs measured, and only a benefit
//! verdict meets the benefit threshold. A loopback non-claim record therefore always denies with
//! `BenchmarkThresholdsUnaccepted`, `BenchmarkLoopback`, `BenchmarkRegression`, and
//! `BenchmarkNoBenefit`, whatever its measurements.

type Ledger = crate::acceleration::ledger::BenchmarkVerdict;
type Outcome = super::ThresholdOutcome;

/// The verdict input of the benchmark record `record` (whose canonical ref is `record_ref`) for the
/// descriptor `descriptor_ref`; none for a record of another payload.
// r[impl molten.consensus.fast_path_acceleration.production_admission]
pub fn benchmark_input(
    record: &crate::acceleration::ledger::EvidenceRecord,
    record_ref: &str,
    descriptor_ref: &str,
) -> Option<super::BenchmarkDecision> {
    let crate::acceleration::ledger::EvidencePayload::Benchmark(benchmark) = &record.payload else {
        return None;
    };
    let (non_regression, benefit) = match benchmark.verdict {
        Ledger::Benefit => (Outcome::Met, Outcome::Met),
        Ledger::NonRegression => (Outcome::Met, Outcome::Missed),
        Ledger::Regression | Ledger::Inconclusive => (Outcome::Missed, Outcome::Missed),
    };
    Some(super::BenchmarkDecision {
        verdict_ref: alloc::string::String::from(record_ref),
        descriptor_ref: alloc::string::String::from(descriptor_ref),
        environment_ref: record.scope.environment_ref.clone(),
        thresholds_ref: benchmark.thresholds_ref.clone(),
        non_regression,
        benefit,
        thresholds: benchmark.thresholds,
        environment: benchmark.environment,
    })
}
