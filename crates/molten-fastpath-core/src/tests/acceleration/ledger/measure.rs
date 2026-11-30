//! Benchmark evidence: a loopback, environment-unbound, non-claim record against an unaccepted
//! threshold set validates and binds every label and metric; a record that claims a benefit or
//! non-regression, names an accepted threshold set, binds an environment, measures an arm twice,
//! or carries an empty or inverted measurement is refused offline.

type Issue = super::fixtures::Issue;
type Payload = super::fixtures::Payload;
type Benchmark = crate::acceleration::ledger::BenchmarkDecision;
type Mutation = fn(&mut Benchmark);

fn issues_of(benchmark: Benchmark) -> Vec<Issue> {
    super::fixtures::issues_of(Payload::Benchmark(benchmark))
}

fn first_run(benchmark: &mut Benchmark) -> &mut crate::acceleration::ledger::ArmRun {
    benchmark.runs.first_mut().expect("the fixture measures runs")
}

fn benchmark(record: &mut super::Record) -> &mut Benchmark {
    match &mut record.payload {
        Payload::Benchmark(benchmark) => benchmark,
        other => panic!("not a benchmark: {other:?}"),
    }
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn a_loopback_non_claim_benchmark_validates_and_binds_every_label_and_metric() {
    assert_eq!(issues_of(super::fixtures::benchmark()), Vec::new());
    let base = super::fixtures::record(Payload::Benchmark(super::fixtures::benchmark()));
    super::assert_binds(&base, &[
        |record| benchmark(record).verdict = crate::acceleration::ledger::BenchmarkVerdict::Regression,
        |record| benchmark(record).environment = crate::acceleration::ledger::BenchmarkEnvironment::RttBound,
        |record| benchmark(record).binding = crate::acceleration::ledger::EnvironmentBinding::Bound,
        |record| benchmark(record).claim = crate::acceleration::ledger::BenchmarkClaim::Claim,
        |record| benchmark(record).thresholds = crate::acceleration::ledger::ThresholdStatus::Accepted,
        |record| first_run(benchmark(record)).replicas += 2,
        |record| first_run(benchmark(record)).metrics.latency.max_micros += 1,
        |record| first_run(benchmark(record)).metrics.throughput_milliops += 1,
        |record| first_run(benchmark(record)).metrics.cpu_micros += 1,
        |record| first_run(benchmark(record)).metrics.peak_rss_kib += 1,
        |record| first_run(benchmark(record)).metrics.network_bytes += 1,
        |record| first_run(benchmark(record)).metrics.contention.conflicts += 1,
        |record| first_run(benchmark(record)).metrics.recovery_micros = None,
        |record| benchmark(record).runs.reverse(),
    ]);
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn claims_accepted_thresholds_and_bound_environments_are_refused() {
    let cases: [(Mutation, Issue); 6] = [
        (
            |benchmark| benchmark.claim = crate::acceleration::ledger::BenchmarkClaim::Claim,
            Issue::BenchmarkClaimed,
        ),
        (
            |benchmark| benchmark.verdict = crate::acceleration::ledger::BenchmarkVerdict::Benefit,
            Issue::BenchmarkClaimed,
        ),
        (
            |benchmark| benchmark.verdict = crate::acceleration::ledger::BenchmarkVerdict::NonRegression,
            Issue::BenchmarkClaimed,
        ),
        (
            |benchmark| benchmark.thresholds = crate::acceleration::ledger::ThresholdStatus::Accepted,
            Issue::ThresholdAccepted,
        ),
        (
            |benchmark| benchmark.environment = crate::acceleration::ledger::BenchmarkEnvironment::RttBound,
            Issue::EnvironmentBound,
        ),
        (
            |benchmark| benchmark.binding = crate::acceleration::ledger::EnvironmentBinding::Bound,
            Issue::EnvironmentBound,
        ),
    ];
    for (mutate, issue) in cases {
        let mut benchmark = super::fixtures::benchmark();
        mutate(&mut benchmark);
        assert_eq!(issues_of(benchmark), vec![issue]);
    }
    let mut regression = super::fixtures::benchmark();
    regression.verdict = crate::acceleration::ledger::BenchmarkVerdict::Regression;
    assert_eq!(issues_of(regression), Vec::new(), "a measured regression is a finding, not a claim");
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn duplicated_empty_or_inverted_runs_are_refused() {
    let cases: [(Mutation, Issue); 7] = [
        (|benchmark| benchmark.runs.push(benchmark.runs[0]), Issue::DuplicateArm),
        (|benchmark| first_run(benchmark).replicas = 0, Issue::ZeroCount),
        (|benchmark| first_run(benchmark).metrics.operations = 0, Issue::ZeroCount),
        (|benchmark| first_run(benchmark).metrics.elapsed_micros = 0, Issue::ZeroCount),
        (|benchmark| first_run(benchmark).metrics.latency.p50_micros += 1_000, Issue::LatencyInverted),
        (|benchmark| first_run(benchmark).metrics.latency.max_micros = 0, Issue::LatencyInverted),
        (|benchmark| first_run(benchmark).metrics.latency.samples += 1_000, Issue::LatencyInverted),
    ];
    for (mutate, issue) in cases {
        let mut benchmark = super::fixtures::benchmark();
        mutate(&mut benchmark);
        let issues = issues_of(benchmark);
        assert!(issues.contains(&issue), "missing {issue} in {issues:?}");
    }
    let mut unnamed = super::fixtures::benchmark();
    unnamed.run_ref.clear();
    assert_eq!(issues_of(unnamed), vec![Issue::EmptyField("benchmark run ref")]);
}

// r[verify molten.consensus.no_std_raft_and_reliability_kernels]
#[test]
fn benchmark_issues_name_their_family() {
    let codes = [
        (Issue::BenchmarkClaimed, "benchmark-claimed"),
        (Issue::ThresholdAccepted, "threshold-accepted"),
        (Issue::EnvironmentBound, "environment-bound"),
        (Issue::DuplicateArm, "duplicate-arm"),
    ];
    for (issue, code) in codes {
        assert_eq!(crate::Rejection::from(issue).to_string(), format!("acceleration-evidence:{code}"));
    }
}
