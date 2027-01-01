//! Plan risk (8), disabled-path equivalence. One client workload runs on a scoped live replica
//! (`cluster`) once with no shell and once through `FastPathRuntime::start` under every decision
//! that does not admit the live harness: base-only, denied, fallback-to-base, and an admitted
//! simulation composite. Each shelled run must stay inactive for the right reason, hand nothing to
//! the fast-path wire, create no fast-acceptance table, commit every submission on the original
//! path, and leave the base replica's state and evidence byte-identical to the run without it.

type Decision = molten_fastpath_core::acceleration::compose::SelectionDecision;
type Descriptor = molten_fastpath_core::acceleration::blueprint::ProfileDescriptor;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Operation = crate::fabric_consistency::fastpath::shell::FastPathOperation;
type Reason = crate::fabric_consistency::fastpath::shell::InactiveReason;
type Status = crate::fabric_consistency::fastpath::shell::FastPathReadback;
type Mode = crate::fabric_consistency::fastpath::SelectionMode;

const WORKLOAD: [(&str, u64, &str); 3] = [("session-a", 1, "k1"), ("session-b", 1, "k2"), ("session-a", 2, "k1")];

/// What one run leaves on the base replica and its clients.
#[derive(Debug, PartialEq, Eq)]
struct Run {
    state: crate::fabric_consistency::raft::ReplicaState,
    evidence: crate::fabric_consistency::raft::ReplicaLedger,
    record_refs: Vec<String>,
    health_ref: String,
    committed: Vec<String>,
    outcomes: Vec<Outcome>,
}

/// A shelled run and what the shell itself reported and touched.
struct Shelled {
    run: Run,
    status: Status,
    wire: super::super::cluster::ports::Recording,
    has_table: bool,
}

fn workload(cluster: &super::super::cluster::ReplicaSet) -> Vec<Operation> {
    let fencing_epoch = cluster.leader.state().profile.fencing_epoch;
    WORKLOAD
        .iter()
        .map(|(session, sequence, key)| {
            let operation = super::super::operation(session, *sequence);
            let command = super::super::put(&operation, key);
            Operation {
                operation,
                command,
                fencing_epoch,
            }
        })
        .collect()
}

fn request_refs(operations: &[Operation]) -> Vec<String> {
    operations
        .iter()
        .map(|operation| crate::fabric_consistency::fastpath::shell::request_ref(&operation.operation).expect("ref"))
        .collect()
}

fn finish(cluster: &super::super::cluster::ReplicaSet, outcomes: Vec<Outcome>) -> Run {
    let evidence = cluster.leader.evidence().clone();
    Run {
        state: cluster.leader.state().clone(),
        record_refs: evidence.records().iter().map(|record| record.evidence_ref.clone()).collect(),
        health_ref: cluster.leader.aggregate_health_evidence().expect("aggregate health").evidence_ref,
        evidence,
        committed: cluster.committed(),
        outcomes,
    }
}

/// The workload on the original path alone: a submission's outcome is whether the base committed
/// it.
async fn without_wrapper() -> Run {
    let mut cluster = super::super::cluster::ReplicaSet::elected().await;
    let mut outcomes: [Outcome; WORKLOAD.len()] = std::array::from_fn(|_| Outcome::Uncertain);
    for (outcome, operation) in outcomes.iter_mut().zip(workload(&cluster)) {
        let receipt = cluster.commit(&operation).await;
        assert_eq!(receipt, crate::fabric_consistency::fastpath::shell::ProposalReceipt::Appended);
        let request_ref = crate::fabric_consistency::fastpath::shell::request_ref(&operation.operation).expect("ref");
        if cluster.leader.state().completed_requests.contains_key(&request_ref) {
            *outcome = Outcome::Committed;
        }
    }
    finish(&cluster, Vec::from(outcomes))
}

/// The same workload submitted through a service started under `decision`.
async fn with_wrapper(decision: &Decision, descriptor: Descriptor) -> Shelled {
    let mut cluster = super::super::cluster::ReplicaSet::elected().await;
    let storage = super::super::cluster::Storage::new();
    let wire = super::super::cluster::ports::Recording::default();
    let mut service = super::super::cluster::start(decision, descriptor, &cluster.leader, (&storage, &wire));
    let mut outcomes: [Outcome; WORKLOAD.len()] = std::array::from_fn(|_| Outcome::Uncertain);
    for (outcome, operation) in outcomes.iter_mut().zip(workload(&cluster)) {
        *outcome = super::super::cluster::submit(&mut service, &mut cluster, operation).await;
    }
    Shelled {
        run: finish(&cluster, Vec::from(outcomes)),
        status: service.status().expect("status"),
        wire,
        has_table: storage.has_table(),
    }
}

/// Every decision that runs no live fast path, each with the descriptor it was decided on.
fn inactive_decisions() -> Vec<(Decision, Descriptor, Reason)> {
    let simulation =
        super::super::cluster::descriptor(Mode::DeterministicSimulation, super::super::super::fixtures::ENVIRONMENT);
    let production = super::super::cluster::descriptor(Mode::Production, super::super::super::fixtures::ENVIRONMENT);
    let mut disabled = simulation.clone();
    disabled.enablement = molten_fastpath_core::acceleration::blueprint::EnablementPosture::Disabled;
    let denied = super::super::cluster::admit(&production);
    let fallback = super::super::cluster::admit(&disabled);
    let simulated = super::super::cluster::admit(&simulation);
    assert!(matches!(denied, Decision::Denied(_)), "{denied:?}");
    assert!(matches!(fallback, Decision::FallbackToBase(_)), "{fallback:?}");
    assert!(matches!(simulated, Decision::Admitted(_)), "{simulated:?}");
    vec![
        (Decision::BaseOnly, simulation.clone(), Reason::NotAdmitted),
        (denied, production, Reason::NotAdmitted),
        (fallback, disabled, Reason::NotAdmitted),
        (simulated, simulation, Reason::SelectionNotLiveHarness),
    ]
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[tokio::test]
async fn the_workload_commits_on_the_original_path_without_a_wrapper() {
    let base = without_wrapper().await;
    let cluster = super::super::cluster::ReplicaSet::elected().await;
    assert_eq!(base.outcomes, vec![Outcome::Committed; WORKLOAD.len()]);
    assert_eq!(base.committed, request_refs(&workload(&cluster)));
    assert!(cluster.committed().is_empty());
    assert_ne!(base.health_ref, finish(&cluster, Vec::new()).health_ref, "evidence must reflect the workload");
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[tokio::test]
async fn every_inactive_decision_leaves_the_base_replica_as_without_the_wrapper() {
    let base = without_wrapper().await;
    for (decision, descriptor, reason) in inactive_decisions() {
        let shelled = with_wrapper(&decision, descriptor).await;
        assert!(!shelled.status.is_active, "{decision:?}");
        assert_eq!(shelled.status.inactive_reason, Some(reason));
        assert!(!shelled.status.is_production_admitted);
        assert_eq!(shelled.status.evidence_records, 1);
        assert_eq!(shelled.wire.sent(), 0, "{decision:?}");
        assert_eq!(shelled.wire.polled(), 0, "{decision:?}");
        assert!(!shelled.has_table, "{decision:?}");
        assert_eq!(shelled.run, base, "{decision:?}");
    }
}

molten_fastpath_core::with_loopback_harness! {
    /// The probes above are not vacuous: an admitted loopback-harness service creates the table and
    /// polls its wire on its first turn.
    // r[verify molten.consensus.fast_path_acceleration.production_admission]
    #[tokio::test]
    async fn an_admitted_harness_service_creates_the_table_and_uses_its_wire() {
        let mut cluster = super::super::cluster::ReplicaSet::elected().await;
        let storage = super::super::cluster::Storage::new();
        let wire = super::super::cluster::ports::Recording::default();
        let descriptor = super::super::cluster::descriptor(
            Mode::ExperimentalLoopbackHarness,
            molten_fastpath_core::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT,
        );
        let decision = super::super::cluster::admit(&descriptor);
        assert!(!storage.has_table());
        let mut service = super::super::cluster::start(&decision, descriptor, &cluster.leader, (&storage, &wire));
        service.step(&mut cluster.leader).await.expect("service step");
        assert!(service.status().expect("status").is_active);
        assert!(storage.has_table());
        assert!(wire.polled() > 0);
    }
}
