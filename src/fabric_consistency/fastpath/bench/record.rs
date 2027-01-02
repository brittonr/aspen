//! The canonical benchmark record of one profile run: per-arm latency, throughput, CPU, memory,
//! network, contention, and failure-recovery measurements, labelled loopback, environment-unbound,
//! and non-claim, with an inconclusive verdict against the profile's unaccepted threshold set. It
//! is appended to a fast-path evidence ledger after the admission record of the experimental
//! descriptor the fast arms ran, written as a run directory, and verified offline; as a production
//! verdict input it denies.

#![cfg(test)]

type Ledger = molten_fastpath_core::acceleration::ledger::BenchmarkDecision;
type Payload = molten_fastpath_core::acceleration::ledger::EvidencePayload;
type Descriptor = molten_fastpath_core::acceleration::blueprint::ProfileDescriptor;

const MEDIAN_PERCENT: u64 = 50;
const TAIL_PERCENT: u64 = 99;
const WHOLE_PERCENT: u64 = 100;
const MILLI_OPS_PER_MICRO: u128 = 1_000_000_000;

/// Nearest-rank percentiles and the maximum of `samples`; all zero without samples.
pub(super) fn latency_profile(samples: &[u64]) -> molten_fastpath_core::acceleration::ledger::LatencyProfile {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let rank = |percent: u64| {
        let count = u64::try_from(sorted.len()).unwrap_or(u64::MAX);
        let index = (count.saturating_mul(percent).div_ceil(WHOLE_PERCENT)).saturating_sub(1);
        usize::try_from(index).ok().and_then(|index| sorted.get(index)).copied().unwrap_or_default()
    };
    molten_fastpath_core::acceleration::ledger::LatencyProfile {
        samples: u64::try_from(sorted.len()).unwrap_or(u64::MAX),
        p50_micros: rank(MEDIAN_PERCENT),
        p99_micros: rank(TAIL_PERCENT),
        max_micros: sorted.last().copied().unwrap_or_default(),
    }
}

#[derive(Clone, Copy)]
pub(super) struct ElapsedMicros(pub(super) u64);

/// Operations per second in thousandths; zero for an unmeasured duration.
pub(super) fn throughput_milliops(operations: u64, duration: ElapsedMicros) -> u64 {
    let rate = u128::from(operations).saturating_mul(MILLI_OPS_PER_MICRO).checked_div(u128::from(duration.0));
    rate.map_or(0, |rate| u64::try_from(rate).unwrap_or(u64::MAX))
}

/// The ledger run of `arm`'s samples over `replicas` processes.
pub(super) fn arm_run(
    arm: super::profile::Arm,
    replicas: usize,
    samples: &super::run::ArmSamples,
) -> molten_fastpath_core::acceleration::ledger::ArmRun {
    let latency = latency_profile(&samples.latencies);
    molten_fastpath_core::acceleration::ledger::ArmRun {
        arm: arm.ledger(),
        replicas: u32::try_from(replicas).unwrap_or(u32::MAX),
        metrics: molten_fastpath_core::acceleration::ledger::RunMetrics {
            operations: latency.samples.saturating_add(samples.batch_operations),
            elapsed_micros: samples.elapsed_micros,
            latency,
            throughput_milliops: throughput_milliops(samples.batch_operations, ElapsedMicros(samples.batch_micros)),
            cpu_micros: samples.processes.iter().map(|process| process.cpu_micros).sum(),
            peak_rss_kib: samples.processes.iter().map(|process| process.peak_rss_kib).max().unwrap_or_default(),
            network_bytes: samples.network_bytes,
            contention: samples.contention,
            recovery_micros: samples.recovery_micros,
        },
    }
}

/// The arm's position among the four arms, for the run ref.
fn arm_position(arm: molten_fastpath_core::acceleration::ledger::BenchmarkArm) -> u64 {
    match arm {
        molten_fastpath_core::acceleration::ledger::BenchmarkArm::Base => 0,
        molten_fastpath_core::acceleration::ledger::BenchmarkArm::AccelerationDisabled => 1,
        molten_fastpath_core::acceleration::ledger::BenchmarkArm::FixedAttempt => 2,
        molten_fastpath_core::acceleration::ledger::BenchmarkArm::Adaptive => 3,
    }
}

/// The run's ref: the canonical hash of the profile ref and every arm's measurements.
fn run_ref(
    profile: &super::profile::WorkloadSpec,
    runs: &[molten_fastpath_core::acceleration::ledger::ArmRun],
) -> crate::failures::Result<String> {
    let arms = runs
        .iter()
        .map(|run| {
            let metrics = run.metrics;
            crate::codec::record("fastpath-bench-arm-v1", vec![
                crate::codec::u64_value(arm_position(run.arm)),
                crate::codec::u64_value(metrics.operations),
                crate::codec::u64_value(metrics.elapsed_micros),
                crate::codec::u64_value(metrics.latency.max_micros),
                crate::codec::u64_value(metrics.cpu_micros),
                crate::codec::u64_value(metrics.network_bytes),
            ])
        })
        .collect::<Vec<_>>();
    debug_assert_eq!(arms.len(), runs.len());
    debug_assert!(!profile.profile_ref().is_empty());
    crate::codec::canonical_hash(&crate::codec::record("fastpath-bench-run-v1", vec![
        crate::codec::string(profile.profile_ref()),
        crate::codec::sequence(arms),
    ]))
}

/// The loopback non-claim benchmark decision of `runs`.
pub(super) fn benchmark(
    profile: &super::profile::WorkloadSpec,
    runs: Vec<molten_fastpath_core::acceleration::ledger::ArmRun>,
) -> crate::failures::Result<Ledger> {
    Ok(Ledger {
        benchmark_profile_ref: profile.profile_ref(),
        thresholds_ref: super::profile::THRESHOLDS_REF.to_owned(),
        run_ref: run_ref(profile, &runs)?,
        runs,
        verdict: molten_fastpath_core::acceleration::ledger::BenchmarkVerdict::Inconclusive,
        environment: molten_fastpath_core::acceleration::ledger::BenchmarkEnvironment::Loopback,
        binding: molten_fastpath_core::acceleration::ledger::EnvironmentBinding::Unbound,
        claim: molten_fastpath_core::acceleration::ledger::BenchmarkClaim::NonClaim,
        thresholds: molten_fastpath_core::acceleration::ledger::ThresholdStatus::Unaccepted,
    })
}

/// The experimental descriptor the fast arms' children run, with its admission evidence and the
/// evidence scope of a three-voter group.
pub(super) fn admitted_descriptor() -> crate::failures::Result<(Descriptor, Payload, molten_fastpath_core::acceleration::ledger::EvidenceScope)> {
    let group = crate::fabric_consistency::raft::tests::active_group();
    let state = crate::fabric_consistency::raft::tests::started_state(&group, super::super::VOTERS[0]);
    let (decision, descriptor) = super::super::support::profile::decision(&state, true)?;
    let binding = crate::fabric_consistency::fastpath::shell::replica_binding(&descriptor, &state);
    let admission = molten_fastpath_core::acceleration::ledger::AdmissionEvidence::observe(
        &decision,
        descriptor.environment.selection,
        &binding,
    );
    let scope = molten_fastpath_core::acceleration::ledger::EvidenceScope {
        group_ref: state.profile.group_binding_ref.clone(),
        service_profile_ref: crate::fabric_consistency::raft::tests::test_ref("fastpath-bench-service-profile"),
        acceleration: descriptor.identity.clone(),
        generation: descriptor.generation,
        base: descriptor.base.clone(),
        environment_ref: descriptor.environment.environment_ref.clone(),
        config_epoch: state.membership.config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
    };
    debug_assert!(!scope.group_ref.is_empty());
    debug_assert!(!scope.environment_ref.is_empty());
    Ok((descriptor, Payload::Admission(admission), scope))
}

/// A ledger holding the admission record and then `benchmark`, and the benchmark record's ref; an
/// invalid benchmark record is refused, so it yields none.
pub(super) fn ledger(
    benchmark: Ledger,
) -> crate::failures::Result<(crate::fabric_consistency::fastpath::shell::FastPathLedger, Option<String>)> {
    let (descriptor, admission, scope) = admitted_descriptor()?;
    let mut ledger =
        crate::fabric_consistency::fastpath::shell::FastPathLedger::new(scope, descriptor.resources, descriptor.non_claims);
    ledger.append(admission)?;
    let benchmark_ref = ledger.append(Payload::Benchmark(benchmark))?;
    Ok((ledger, benchmark_ref))
}

/// A temporary node root's storage namespace for a run directory.
pub(super) fn storage() -> (cap_tempfile::TempDir, molten_node_host::node_state::Scope) {
    let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("temporary node root");
    let root = molten_node_host::node_state::DirectoryRoot::from_dir(temporary.try_clone().expect("clone root"));
    root.create_layout().expect("node state layout");
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage).expect("storage namespace");
    (temporary, storage)
}

/// `ledger`'s run directory verifies offline, and its benchmark record `benchmark_ref`, fed to the
/// production verdict for the descriptor the fast arms ran through the registered base port,
/// denies with an unaccepted threshold set, a loopback benchmark, no operator approval (H3), and no
/// base production receipt (H1).
// r[verify molten.consensus.fast_path_acceleration.production_admission]
pub(super) fn assert_verifies_and_denies(
    ledger: &crate::fabric_consistency::fastpath::shell::FastPathLedger,
    benchmark_ref: &str,
) {
    use molten_fastpath_core::acceleration::warrant::BaseProductionAdmissionPort as _;
    let (_root, storage) = storage();
    crate::fabric_consistency::fastpath::shell::write_run(&storage, ledger).expect("write run");
    let verification = crate::fabric_consistency::fastpath::shell::check_run(&storage).expect("verify run");
    assert!(verification.is_valid(), "{:?}", verification.issues);
    let entry = ledger.entries().iter().find(|entry| entry.record_ref == benchmark_ref).expect("benchmark record");
    let (descriptor, _, _) = admitted_descriptor().expect("benchmark descriptor");
    let descriptor_ref = crate::fabric_consistency::raft::tests::test_ref("fastpath-bench-descriptor");
    let benchmark = molten_fastpath_core::acceleration::verdict::benchmark_input(
        &entry.record,
        molten_fastpath_core::acceleration::verdict::BenchmarkInputRefs {
            record_ref: benchmark_ref,
            descriptor_ref: &descriptor_ref,
        },
    )
    .expect("a benchmark verdict input");
    let base = crate::fabric_consistency::fastpath::RegisteredBaseProduction.decide(
        &molten_fastpath_core::acceleration::warrant::BaseProductionAdmissionRequest {
            base: &descriptor.base,
            environment_ref: &descriptor.environment.environment_ref,
        },
    );
    let input = molten_fastpath_core::acceleration::verdict::ProductionInput {
        request: molten_fastpath_core::acceleration::verdict::ProductionRequest {
            descriptor: &descriptor,
            descriptor_ref: &descriptor_ref,
            evaluated_at: None,
        },
        base_receipt: &base,
        evidence: None,
        benchmark_verdict: Some(&benchmark),
        approval: None,
        rollback_ref: &descriptor.rollback_posture_ref,
    };
    let molten_fastpath_core::acceleration::verdict::ProductionDecision::Denied(issues) =
        molten_fastpath_core::acceleration::verdict::decide_production(&input)
    else {
        panic!("a loopback benchmark record admitted production");
    };
    let required = [
        molten_fastpath_core::acceleration::verdict::ProductionIssue::BenchmarkThresholdsUnaccepted,
        molten_fastpath_core::acceleration::verdict::ProductionIssue::BenchmarkLoopback,
        molten_fastpath_core::acceleration::verdict::ProductionIssue::ApprovalMissing,
        molten_fastpath_core::acceleration::verdict::ProductionIssue::BaseNotProductionAdmitted,
    ];
    for reason in required {
        assert!(issues.contains(&reason), "missing {reason} in {issues:?}");
    }
}
