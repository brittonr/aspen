//! The harness's pure parts and its evidence, without a cluster: percentile and throughput
//! summaries, procfs parsing, the adaptive arm's route, and the benchmark record's ledger, offline
//! verification, and production verdict. The cluster runs are in `run`.

type Arm = super::profile::Arm;
type Payload = molten_fastpath_core::acceleration::ledger::EvidencePayload;
type Benchmark = molten_fastpath_core::acceleration::ledger::BenchmarkDecision;
type RunIssue = crate::fabric_consistency::fastpath::shell::RunIssue;
type Issue = molten_fastpath_core::acceleration::ledger::EvidenceIssue;
type Observation = molten_fastpath_core::acceleration::helm::gauge::Observation;

const STAT: &str = "4242 (tokio worker) S 1 4242 4242 0 -1 4194560 900 0 0 0 250 50 0 0 20 0 9 0 100";

fn path(value: &str) -> molten_node_host::node_state::RelativePath {
    molten_node_host::node_state::RelativePath::parse(value).expect("run path")
}

/// Synthetic samples of one arm: fixture data for the record's shape, not a measurement.
pub(super) fn samples() -> super::run::ArmSamples {
    super::run::ArmSamples {
        latencies: vec![3_000, 1_000, 2_000, 4_000],
        batch_operations: 8,
        batch_micros: 4_000,
        elapsed_micros: 20_000,
        processes: vec![super::probe::ChildSample {
            cpu_micros: 10_000,
            peak_rss_kib: 2_048,
        }],
        network_bytes: 4_096,
        contention: molten_fastpath_core::acceleration::ledger::Contention {
            fast_commits: 1,
            conflicts: 1,
            fallbacks: 0,
        },
        recovery_micros: Some(5_000),
    }
}

pub(super) fn synthetic_benchmark() -> Benchmark {
    let profile = super::profile::smoke();
    let runs = Arm::ALL.iter().map(|arm| super::record::arm_run(*arm, profile.replicas, &samples())).collect();
    super::record::benchmark(&profile, runs).expect("benchmark record")
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn latency_and_throughput_summaries_use_nearest_rank_and_thousandths() {
    let hundred: Vec<u64> = (1..=100).rev().collect();
    let profile = super::record::latency_profile(&hundred);
    assert_eq!((profile.samples, profile.p50_micros, profile.p99_micros, profile.max_micros), (100, 50, 99, 100));
    let single = super::record::latency_profile(&[7]);
    assert_eq!((single.p50_micros, single.p99_micros, single.max_micros), (7, 7, 7));
    assert_eq!(super::record::latency_profile(&[]).samples, 0);
    assert_eq!(
        super::record::throughput_milliops(8, super::record::ElapsedMicros(4_000)),
        2_000_000,
        "8 puts in 4 ms is 2000 per second"
    );
    assert_eq!(
        super::record::throughput_milliops(8, super::record::ElapsedMicros(0)),
        0,
        "an unmeasured duration has no throughput"
    );
}

#[test]
fn procfs_entries_parse_and_malformed_entries_fail_closed() {
    assert_eq!(super::probe::cpu_micros_of_stat(STAT).expect("stat"), 3_000_000, "300 ticks of 10 ms");
    assert!(super::probe::cpu_micros_of_stat("4242 (truncated) S 1 2").is_err());
    assert!(super::probe::cpu_micros_of_stat("no command name").is_err());
    let status = "Name:\tmolten\nVmPeak:\t  9000 kB\nVmHWM:\t    2048 kB\n";
    assert_eq!(super::probe::peak_rss_kib_of_status(status).expect("status"), 2_048);
    assert!(super::probe::peak_rss_kib_of_status("Name:\tmolten\n").is_err());
    assert!(super::probe::peak_rss_kib_of_status("VmHWM:\t2048 MB\n").is_err());
    let dev = "Inter-|   Receive\n face |bytes\n    lo: 1000 10 0 0 0 0 0 0 1234 10 0 0 0 0 0 0\n  eth0: 1 1 0 0 0 0 0 0 9 1 0 0 0 0 0 0\n";
    assert_eq!(super::probe::loopback_bytes_of_dev(dev).expect("net/dev"), 1_234);
    assert!(super::probe::loopback_bytes_of_dev("  eth0: 1 1 0 0 0 0 0 0 9 1\n").is_err());
    assert!(super::probe::loopback_bytes_of_dev("    lo: 1000 10\n").is_err());
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn the_adaptive_arm_routes_by_its_profile_and_the_fixed_arm_always_attempts() {
    use crate::fabric_consistency::fastpath::shell::FastPathRouter;
    let profile = super::route::adaptive_loopback();
    molten_fastpath_core::acceleration::helm::course::validate(&profile).expect("the adaptive profile validates");
    let available = molten_fastpath_core::acceleration::compose::PathAvailability {
        base_available: true,
        fast_available: true,
    };
    let mut adaptive = super::route::ArmSelector::for_shell(super::super::codec::script::Shell::Adaptive).expect("adaptive route");
    let without_telemetry = adaptive.route(available);
    assert_eq!(without_telemetry.choice, molten_fastpath_core::acceleration::helm::RouteChoice::OriginalOnly);
    let mut fixed = super::route::ArmSelector::for_shell(super::super::codec::script::Shell::Admitted).expect("fixed route");
    assert_eq!(fixed.route(available).choice, molten_fastpath_core::acceleration::helm::RouteChoice::FastAttempt);
    let base = super::route::scale(Observation::BaseLatency { elapsed_ticks: 4_999 });
    assert_eq!(base, Observation::BaseLatency { elapsed_ticks: 4 }, "5 ms of the time port is 4 whole routing ticks");
    let health = Observation::FastHealth { healthy: true };
    assert_eq!(super::route::scale(health), health);
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn a_benchmark_record_verifies_offline_and_denies_production() {
    let (ledger, benchmark_ref) = super::record::ledger(synthetic_benchmark()).expect("benchmark ledger");
    let benchmark_ref = benchmark_ref.expect("the non-claim record is accepted");
    super::record::assert_verifies_and_denies(&ledger, &benchmark_ref);
}

/// Each claiming label, forged into an otherwise valid run directory, is refused offline; the
/// ledger itself refuses to hold it.
// r[verify molten.consensus.fast_path_acceleration.evidence]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn the_offline_verifier_refuses_claims_accepted_thresholds_and_bound_environments() {
    type Mutation = fn(&mut Benchmark);
    let cases: [(Mutation, Issue); 6] = [
        (|benchmark| benchmark.claim = molten_fastpath_core::acceleration::ledger::BenchmarkClaim::Claim, Issue::BenchmarkClaimed),
        (|benchmark| benchmark.verdict = molten_fastpath_core::acceleration::ledger::BenchmarkVerdict::Benefit, Issue::BenchmarkClaimed),
        (
            |benchmark| benchmark.verdict = molten_fastpath_core::acceleration::ledger::BenchmarkVerdict::NonRegression,
            Issue::BenchmarkClaimed,
        ),
        (
            |benchmark| benchmark.thresholds = molten_fastpath_core::acceleration::ledger::ThresholdStatus::Accepted,
            Issue::ThresholdAccepted,
        ),
        (
            |benchmark| benchmark.environment = molten_fastpath_core::acceleration::ledger::BenchmarkEnvironment::RttBound,
            Issue::EnvironmentBound,
        ),
        (
            |benchmark| benchmark.binding = molten_fastpath_core::acceleration::ledger::EnvironmentBinding::Bound,
            Issue::EnvironmentBound,
        ),
    ];
    for (mutate, issue) in cases {
        let mut forged = synthetic_benchmark();
        mutate(&mut forged);
        let (refused, refused_ref) = super::record::ledger(forged.clone()).expect("ledger");
        assert_eq!((refused_ref, refused.refused()), (None, 1), "the ledger refuses {issue}");
        let verification = verify_forged(forged);
        assert_eq!(verification.issues, vec![RunIssue::Benchmark(1, issue)]);
    }
}

/// Write a valid run, then replace its benchmark record with `forged` and re-seal the manifest.
fn verify_forged(forged: Benchmark) -> crate::fabric_consistency::fastpath::shell::RunVerification {
    let (ledger, _) = super::record::ledger(synthetic_benchmark()).expect("benchmark ledger");
    let (_root, storage) = super::record::storage();
    crate::fabric_consistency::fastpath::shell::write_run(&storage, &ledger).expect("write run");
    let entries = ledger.entries();
    let record = molten_fastpath_core::acceleration::ledger::EvidenceRecord {
        payload: Payload::Benchmark(forged),
        ..entries[1].record.clone()
    };
    let (bytes, forged_ref) = crate::fabric_consistency::fastpath::shell::record_identity(&record).expect("identity");
    storage.write(&path("fastpath-evidence/record-0001.preserves"), &bytes).expect("forge record");
    let refs = [entries[0].record_ref.clone(), forged_ref];
    let resources = ledger.resources();
    let manifest = crate::codec::record("fastpath-evidence-run-v1", vec![
        crate::codec::string(crate::fabric_consistency::fastpath::shell::FAST_PATH_RUN_SCHEMA),
        crate::codec::record("resource-envelope", vec![
            crate::codec::u64_value(u64::from(resources.max_inflight_fast_attempts)),
            crate::codec::u64_value(u64::from(resources.max_recovery_set)),
            crate::codec::u64_value(u64::from(resources.max_fanout_per_attempt)),
        ]),
        crate::codec::sequence(refs.iter().map(crate::codec::string).collect()),
        crate::codec::string(
            crate::fabric_consistency::fastpath::shell::ledger_ref(refs.iter().map(String::as_str)).expect("ledger ref"),
        ),
        crate::codec::false_value(),
    ]);
    let manifest = crate::codec::canonical_bytes(&manifest).expect("manifest bytes");
    debug_assert!(!manifest.is_empty());
    debug_assert_eq!(refs.len(), 2);
    storage.write(&path("fastpath-evidence/manifest.preserves"), &manifest).expect("re-seal manifest");
    crate::fabric_consistency::fastpath::shell::check_run(&storage).expect("verify forged run")
}
