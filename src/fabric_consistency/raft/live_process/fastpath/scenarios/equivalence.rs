//! Original-only equivalence across three processes. One scripted workload runs twice: on the
//! unmodified base replicas with no service, and with the supervised service started under the
//! same descriptor disabled, which composite admission resolves to a fallback to base. Both runs
//! handle base responses in canonical order, so their evidence depends only on what the replicas
//! did. Every node's canonical base evidence hash, aggregate health, log, and answers are equal
//! across the runs; the disabled run sends and receives zero fast-path frames, binds no fast-path
//! listener, and creates no fast-acceptance table. The hashes are not constant: each moves with the
//! workload.

use super::super::*;

type Put = super::super::codec::script::Put;
type States = std::collections::BTreeMap<&'static str, super::super::codec::state::NodeSnapshot>;

fn workload() -> [Put; 3] {
    [
        Put::new("equivalence-a", PutKey("k1")),
        Put::new("equivalence-b", PutKey("k2")),
        Put::new("equivalence-a2", PutKey("k1")),
    ]
}

/// Every running node's state once it reached the leader's commit index.
fn synced(cluster: &super::super::cluster::Ensemble, leader: &'static str) -> States {
    let leading = cluster.wait(leader, WaitGoal("the leader's state"), |_| true);
    cluster
        .live()
        .into_iter()
        .map(|node_id| {
            let state = cluster.wait(node_id, WaitGoal("the leader's commit index"), |state| {
                state.commit_index == leading.commit_index
            });
            (node_id, state)
        })
        .collect()
}

/// Elect node A with every response handled canonically, commit each put followed by a
/// heartbeat, and stop: the states after the second put and the final states.
fn canonical_run(label: &str, shell: super::super::codec::script::Shell) -> (States, States) {
    let a = VOTERS[0];
    let mut cluster = super::super::cluster::Ensemble::start(label, THREE_STATIC_VOTERS, shell);
    for node_id in cluster.live() {
        cluster.set(node_id, super::super::codec::script::Switch::Canonical, true);
    }
    cluster.elect(a);
    cluster.apply(a, &super::super::codec::script::Command::Heartbeat);
    let mut midway = States::new();
    for (count, put) in workload().iter().enumerate() {
        let reply = cluster.put(a, put);
        assert_eq!(reply.outcome, "committed", "{label} committed {}", put.session);
        cluster.apply(a, &super::super::codec::script::Command::Heartbeat);
        let states = synced(&cluster, a);
        if count == 1 {
            midway = states;
        }
    }
    let finals = cluster.stop();
    debug_assert!(!finals.is_empty());
    (midway, finals)
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
// r[verify molten.consensus.fast_path_acceleration.production_admission]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn three_processes_with_a_disabled_descriptor_match_the_unshelled_base_run() {
    let (base_midway, base) = canonical_run("fastpath-live-equivalence-base", super::super::codec::script::Shell::Absent);
    let (disabled_midway, disabled) =
        canonical_run("fastpath-live-equivalence-disabled", super::super::codec::script::Shell::Disabled);
    let expected = workload().iter().map(Put::request_ref).collect::<Vec<_>>();
    for node_id in &VOTERS[..THREE_STATIC_VOTERS] {
        let (reference, shelled) = (&base[node_id], &disabled[node_id]);
        assert_ne!(reference.process_id, shelled.process_id, "{node_id} ran in distinct processes");
        assert_eq!(shelled.evidence_ref, reference.evidence_ref, "{node_id} canonical base evidence");
        assert_eq!(shelled.health_ref, reference.health_ref, "{node_id} aggregate health evidence");
        assert_eq!(shelled.log, reference.log, "{node_id} base log");
        assert_eq!((shelled.term, shelled.commit_index), (reference.term, reference.commit_index));
        assert_eq!(shelled.replies, reference.replies, "{node_id} answers");
        assert_eq!(shelled.commands(), expected, "{node_id} committed the workload");
        assert!(shelled.markers().is_empty(), "{node_id} logged no recovery marker");
        assert_eq!(disabled_midway[node_id].evidence_ref, base_midway[node_id].evidence_ref);
        assert_eq!(disabled_midway[node_id].health_ref, base_midway[node_id].health_ref);
        assert!(reference.commit_index > base_midway[node_id].commit_index, "{node_id} committed past midway");
        assert!(!shelled.shell.is_active, "{node_id} runs no fast path");
        assert_eq!(shelled.shell.inactive, "NotAdmitted", "{node_id} inactive reason");
        assert_eq!(shelled.shell.supervision, "running");
        assert_eq!(shelled.shell.counters, crate::fabric_consistency::fastpath::shell::FastPathCounters::default());
        assert_eq!(shelled.wire, super::super::codec::state::WireCounts::default(), "{node_id} fast-path frames");
        assert!(!shelled.shell.has_table, "{node_id} created no fast-acceptance table");
        assert!(!reference.shell.has_table, "{node_id} base run has no table");
        assert_eq!(reference.shell.supervision, "", "{node_id} base run started no service");
    }
    let leader = VOTERS[0];
    assert_ne!(base[leader].evidence_ref, base_midway[leader].evidence_ref, "the leader's evidence moves");
    assert_ne!(base[leader].health_ref, base_midway[leader].health_ref, "the leader's health moves");
}
