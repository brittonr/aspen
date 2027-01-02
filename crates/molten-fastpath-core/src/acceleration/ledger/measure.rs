//! Benchmark evidence: the measured runs of one benchmark profile, one per arm, and the labels that
//! keep a run a diagnostic non-claim.
//!
//! No RTT-bound environment is declared (H1) and no operator has accepted a threshold set (H3), so
//! the only valid benchmark record is a loopback, environment-unbound, non-claim run measured
//! against an unaccepted threshold set with an inconclusive verdict. Offline validation refuses a
//! record that claims a benefit or non-regression, names an accepted threshold set, or binds an
//! environment; its measurements describe the host that ran it and nothing else.

type Material = super::Material;
type Issue = super::EvidenceIssue;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum BenchmarkArm {
    Base,
    AccelerationDisabled,
    FixedAttempt,
    Adaptive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum BenchmarkVerdict {
    NonRegression,
    Benefit,
    Regression,
    Inconclusive,
}

/// Where the runs ran: one host's loopback interface, or a declared RTT-bound environment (H1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum BenchmarkEnvironment {
    Loopback,
    RttBound,
}

/// Whether the record binds a declared environment; a loopback run binds none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EnvironmentBinding {
    Unbound,
    Bound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum BenchmarkClaim {
    NonClaim,
    Claim,
}

/// Whether an operator accepted the threshold set the runs were measured against (H3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ThresholdStatus {
    Unaccepted,
    Accepted,
}

/// Client-observed latency of the measured operations, in microseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatencyProfile {
    pub samples: u64,
    pub p50_micros: u64,
    pub p99_micros: u64,
    pub max_micros: u64,
}

/// Fast commits, classified conflicts, and fallbacks the leader's shell counted; zero without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contention {
    pub fast_commits: u64,
    pub conflicts: u64,
    pub fallbacks: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunMetrics {
    pub operations: u64,
    pub elapsed_micros: u64,
    pub latency: LatencyProfile,
    /// Operations per second of the batch phase, in thousandths.
    pub throughput_milliops: u64,
    pub cpu_micros: u64,
    pub peak_rss_kib: u64,
    pub network_bytes: u64,
    pub contention: Contention,
    /// From the fault's heal to the faulted replica holding the faulted commit; none without a
    /// fault.
    pub recovery_micros: Option<u64>,
}

/// One arm's run over `replicas` replica processes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArmRun {
    pub arm: BenchmarkArm,
    pub replicas: u32,
    pub metrics: RunMetrics,
}

/// A benchmark decision against a typed threshold set; it never proves performance outside the
/// measured environment, which its labels and the record's non-claims keep explicit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkDecision {
    pub benchmark_profile_ref: alloc::string::String,
    pub thresholds_ref: alloc::string::String,
    pub run_ref: alloc::string::String,
    pub runs: alloc::vec::Vec<ArmRun>,
    pub verdict: BenchmarkVerdict,
    pub environment: BenchmarkEnvironment,
    pub binding: EnvironmentBinding,
    pub claim: BenchmarkClaim,
    pub thresholds: ThresholdStatus,
}

impl BenchmarkDecision {
    /// The measured arms.
    pub fn arms(&self) -> alloc::collections::BTreeSet<BenchmarkArm> {
        self.runs.iter().map(|run| run.arm).collect()
    }
}

// r[impl molten.consensus.fast_path_acceleration.evidence]
pub(super) fn benchmark_material(benchmark: &BenchmarkDecision) -> Material {
    super::canon::record("benchmark", [
        Material::text(&benchmark.benchmark_profile_ref),
        Material::text(&benchmark.thresholds_ref),
        Material::text(&benchmark.run_ref),
        Material::Sequence(benchmark.runs.iter().map(run_material).collect()),
        Material::Symbol(verdict(benchmark.verdict)),
        Material::Symbol(environment(benchmark.environment)),
        Material::Symbol(binding(benchmark.binding)),
        Material::Symbol(claim(benchmark.claim)),
        Material::Symbol(threshold_status(benchmark.thresholds)),
    ])
}

fn run_material(run: &ArmRun) -> Material {
    super::canon::record("arm-run", [
        Material::Symbol(arm(run.arm)),
        Material::Count(u64::from(run.replicas)),
        super::canon::record("metrics", [
            Material::Count(run.metrics.operations),
            Material::Count(run.metrics.elapsed_micros),
            super::canon::record("latency-profile", [
                Material::Count(run.metrics.latency.samples),
                Material::Count(run.metrics.latency.p50_micros),
                Material::Count(run.metrics.latency.p99_micros),
                Material::Count(run.metrics.latency.max_micros),
            ]),
            Material::Count(run.metrics.throughput_milliops),
            Material::Count(run.metrics.cpu_micros),
            Material::Count(run.metrics.peak_rss_kib),
            Material::Count(run.metrics.network_bytes),
            super::canon::record("contention", [
                Material::Count(run.metrics.contention.fast_commits),
                Material::Count(run.metrics.contention.conflicts),
                Material::Count(run.metrics.contention.fallbacks),
            ]),
            Material::optional(run.metrics.recovery_micros.map(Material::Count)),
        ]),
    ])
}

/// The record's own issues: empty refs, a missing baseline or acceleration arm, a duplicated arm,
/// an empty or inverted measurement, and any claim, accepted threshold, or environment binding.
// r[impl molten.consensus.fast_path_acceleration.evidence]
// r[impl molten.consensus.fast_path_acceleration.nonclaims]
pub(super) fn benchmark_issues(benchmark: &BenchmarkDecision) -> alloc::vec::Vec<Issue> {
    let arms = benchmark.arms();
    let has_baseline = arms.contains(&BenchmarkArm::Base) && arms.contains(&BenchmarkArm::AccelerationDisabled);
    let has_acceleration_arm = arms.contains(&BenchmarkArm::FixedAttempt) || arms.contains(&BenchmarkArm::Adaptive);
    let is_positive_verdict = matches!(benchmark.verdict, BenchmarkVerdict::Benefit | BenchmarkVerdict::NonRegression);
    let is_bound =
        benchmark.environment != BenchmarkEnvironment::Loopback || benchmark.binding != EnvironmentBinding::Unbound;
    let empty = [
        ("benchmark profile ref", &benchmark.benchmark_profile_ref),
        ("benchmark thresholds ref", &benchmark.thresholds_ref),
        ("benchmark run ref", &benchmark.run_ref),
    ]
    .into_iter()
    .filter(|(_, value)| value.trim().is_empty())
    .map(|(field, _)| Issue::EmptyField(field));
    let labels = [
        (!has_baseline).then_some(Issue::BaselineMissing),
        (benchmark.verdict == BenchmarkVerdict::Benefit && !has_acceleration_arm)
            .then_some(Issue::AccelerationArmMissing),
        (arms.len() != benchmark.runs.len()).then_some(Issue::DuplicateArm),
        (benchmark.claim == BenchmarkClaim::Claim || is_positive_verdict).then_some(Issue::BenchmarkClaimed),
        (benchmark.thresholds == ThresholdStatus::Accepted).then_some(Issue::ThresholdAccepted),
        is_bound.then_some(Issue::EnvironmentBound),
    ];
    let measurements = benchmark.runs.iter().flat_map(run_issues);
    debug_assert!(arms.len() <= benchmark.runs.len());
    debug_assert_eq!(labels[0].is_some(), !has_baseline);
    empty.chain(labels.into_iter().flatten()).chain(measurements).collect()
}

fn run_issues(run: &ArmRun) -> impl Iterator<Item = Issue> {
    let metrics = run.metrics;
    let latency = metrics.latency;
    let is_empty = run.replicas == 0 || metrics.operations == 0 || metrics.elapsed_micros == 0;
    let is_inverted = latency.p50_micros > latency.p99_micros
        || latency.p99_micros > latency.max_micros
        || latency.samples > metrics.operations;
    [
        is_empty.then_some(Issue::ZeroCount),
        is_inverted.then_some(Issue::LatencyInverted),
    ]
    .into_iter()
    .flatten()
}

fn arm(arm: BenchmarkArm) -> &'static str {
    match arm {
        BenchmarkArm::Base => "base",
        BenchmarkArm::AccelerationDisabled => "acceleration-disabled",
        BenchmarkArm::FixedAttempt => "fixed-attempt",
        BenchmarkArm::Adaptive => "adaptive",
    }
}

fn verdict(verdict: BenchmarkVerdict) -> &'static str {
    match verdict {
        BenchmarkVerdict::NonRegression => "non-regression",
        BenchmarkVerdict::Benefit => "benefit",
        BenchmarkVerdict::Regression => "regression",
        BenchmarkVerdict::Inconclusive => "inconclusive",
    }
}

fn environment(environment: BenchmarkEnvironment) -> &'static str {
    match environment {
        BenchmarkEnvironment::Loopback => "loopback",
        BenchmarkEnvironment::RttBound => "rtt-bound",
    }
}

fn binding(binding: EnvironmentBinding) -> &'static str {
    match binding {
        EnvironmentBinding::Unbound => "environment-unbound",
        EnvironmentBinding::Bound => "environment-bound",
    }
}

fn claim(claim: BenchmarkClaim) -> &'static str {
    match claim {
        BenchmarkClaim::NonClaim => "non-claim",
        BenchmarkClaim::Claim => "claim",
    }
}

fn threshold_status(status: ThresholdStatus) -> &'static str {
    match status {
        ThresholdStatus::Unaccepted => "unaccepted",
        ThresholdStatus::Accepted => "accepted",
    }
}
