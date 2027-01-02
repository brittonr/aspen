//! One arm of a benchmark profile on a fresh distinct-process loopback cluster: elect the first
//! voter, warm up, time sequential puts and one batch with a shared hot key, run the fault
//! schedule, then read every replica process's CPU and peak memory before stopping it. Every put
//! must commit and every replica must converge; an arm over its duration bound fails.

#![cfg(test)]

use super::*;

type Put = super::super::codec::script::Put;
type States = std::collections::BTreeMap<&'static str, super::super::codec::state::NodeSnapshot>;
type Profile = super::profile::WorkloadSpec;

/// The measurements of one arm, before they become a ledger run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ArmSamples {
    pub(super) latencies: Vec<u64>,
    pub(super) batch_operations: u64,
    pub(super) batch_micros: u64,
    pub(super) elapsed_micros: u64,
    pub(super) processes: Vec<super::probe::ChildSample>,
    pub(super) network_bytes: u64,
    pub(super) contention: molten_fastpath_core::acceleration::ledger::Contention,
    pub(super) recovery_micros: Option<u64>,
}

struct PhaseTag<'a>(&'a str);

struct PartitionRoles {
    leader: &'static str,
    isolated: &'static str,
}

fn put(arm: super::profile::Arm, phase: PhaseTag<'_>, number: u64, key: &str) -> Put {
    Put::new(&format!("bench-{}-{}-{number}", arm.label(), phase.0), super::super::PutKey(key))
}

/// Put through the leader and require it committed.
fn commit(cluster: &mut super::super::cluster::Ensemble, leader: &'static str, put: &Put) {
    let reply = cluster.put(leader, put);
    assert_eq!(reply.outcome, "committed", "benchmark put {} committed", put.request_ref());
}

/// Run `arm` of `profile`.
pub(super) fn measure_arm(profile: &Profile, arm: super::profile::Arm) -> ArmSamples {
    let started = super::probe::now();
    let label = format!("fastpath-bench-{}", arm.label());
    let mut cluster = super::super::cluster::Ensemble::start(&label, profile.replicas, arm.shell());
    let (leader, isolated) = (VOTERS[0], VOTERS[profile.replicas - 1]);
    cluster.elect(leader);
    for number in 0..profile.warmup_operations {
        commit(&mut cluster, leader, &put(arm, PhaseTag("warmup"), number, &format!("w{number}")));
    }
    let network_before = super::probe::loopback_bytes().expect("loopback bytes before the measured phases");
    let measured = super::probe::now();
    let latencies = (0..profile.timed_operations)
        .map(|number| {
            let sent = super::probe::now();
            commit(&mut cluster, leader, &put(arm, PhaseTag("latency"), number, &format!("l{number}")));
            super::probe::micros_since(sent)
        })
        .collect();
    let batch: Vec<Put> = (0..profile.batch_operations)
        .map(|number| {
            let is_hot = number.checked_rem(profile.hot_key_every) == Some(0);
            let key = if is_hot { "hot".to_owned() } else { format!("b{number}") };
            put(arm, PhaseTag("batch"), number, &key)
        })
        .collect();
    let sent = super::probe::now();
    cluster.submit(leader, &batch, super::super::codec::script::When::Now);
    for put in &batch {
        assert_eq!(cluster.answer(leader, put).outcome, "committed", "batch put {} committed", put.request_ref());
    }
    let batch_micros = super::probe::micros_since(sent);
    let recovery_micros = match profile.fault {
        super::profile::FaultSchedule::MinorityPartition => {
            Some(partition(&mut cluster, arm, PartitionRoles { leader, isolated }))
        }
    };
    let settled = cluster.settle(leader);
    let elapsed_micros = super::probe::micros_since(measured);
    let network_after = super::probe::loopback_bytes().expect("loopback bytes after the measured phases");
    let samples = ArmSamples {
        latencies,
        batch_operations: profile.batch_operations,
        batch_micros,
        elapsed_micros,
        processes: processes(&settled),
        network_bytes: network_after.saturating_sub(network_before),
        contention: contention(&settled[leader]),
        recovery_micros,
    };
    assert_arm_shape(arm, &settled);
    cluster.stop();
    assert!(started.elapsed() <= profile.max_arm, "{} arm exceeded its duration bound", arm.label());
    samples
}

/// Isolate `isolated`, commit one put without it, heal, and time its base log's catch-up.
fn partition(
    cluster: &mut super::super::cluster::Ensemble,
    arm: super::profile::Arm,
    roles: PartitionRoles,
) -> u64 {
    cluster.set(roles.isolated, super::super::codec::script::Switch::Isolate, true);
    let missed = put(arm, PhaseTag("partition"), 0, "p0");
    commit(cluster, roles.leader, &missed);
    cluster.set(roles.isolated, super::super::codec::script::Switch::Isolate, false);
    let healed = super::probe::now();
    let request_ref = missed.request_ref();
    cluster.wait(roles.isolated, super::super::WaitGoal("the healed base log"), |state| {
        state.commands().contains(&request_ref)
    });
    super::probe::micros_since(healed)
}

fn processes(settled: &States) -> Vec<super::probe::ChildSample> {
    settled
        .values()
        .map(|state| super::probe::sample_pid(state.process_id).expect("replica process procfs sample"))
        .collect()
}

fn contention(leader: &super::super::codec::state::NodeSnapshot) -> molten_fastpath_core::acceleration::ledger::Contention {
    let counters = leader.shell.counters;
    molten_fastpath_core::acceleration::ledger::Contention {
        fast_commits: counters.fast_commits,
        conflicts: counters.conflicts,
        fallbacks: counters.fallbacks,
    }
}

/// Every replica converged on the leader's commands; only an arm with an active fast path sent
/// fast-path frames, and its services stayed up.
fn assert_arm_shape(arm: super::profile::Arm, settled: &States) {
    let leader = settled.values().next().expect("a settled replica");
    let expected = leader.commands();
    for (node_id, state) in settled {
        assert_eq!(state.commands(), expected, "{node_id} converged");
        assert_eq!(state.shell.is_active, arm.runs_fast_path(), "{node_id} fast path activity");
        if !arm.runs_fast_path() {
            assert_eq!(state.wire.sent, 0, "{node_id} sent no fast-path frame");
        }
    }
    if arm.runs_fast_path() {
        super::super::scenarios::steps::assert_shells_healthy(settled);
    }
}

/// Run every arm of `profile`, one after another, and record, verify, and deny its benchmark.
fn measure_profile(profile: &Profile) {
    let runs = super::profile::Arm::ALL
        .iter()
        .map(|arm| super::record::arm_run(*arm, profile.replicas, &measure_arm(profile, *arm)))
        .collect();
    let benchmark = super::record::benchmark(profile, runs).expect("benchmark record");
    for run in &benchmark.runs {
        // Diagnostic output only: loopback numbers are not a benefit or threshold claim.
        eprintln!("fastpath benchmark {} (loopback, non-claim): {run:?}", profile.profile_ref());
    }
    let (ledger, benchmark_ref) = super::record::ledger(benchmark).expect("benchmark ledger");
    let benchmark_ref = benchmark_ref.expect("the measured non-claim record is valid");
    super::record::assert_verifies_and_denies(&ledger, &benchmark_ref);
}

/// The CI smoke run: every arm of `loopback_smoke` on three loopback replica processes.
// r[verify molten.consensus.fast_path_acceleration.production_admission]
// r[verify molten.consensus.fast_path_acceleration.evidence]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn loopback_benchmark_smoke_measures_every_arm_and_records_a_denied_non_claim() {
    measure_profile(&super::profile::smoke());
}
