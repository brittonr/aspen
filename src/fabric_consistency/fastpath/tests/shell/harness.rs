//! An admitted loopback-harness service beside a scoped live replica (operator decision D1): it
//! runs live only when its composite matches the replica and its fan-out reaches every voter, binds
//! the 65,536-operation tracking bound, admits no production, and carries the descriptor's
//! non-claims. An inactive service feeds client submissions to the base replica on the original
//! path. Items naming the harness selection exist only where `molten-fastpath-core/test-fixtures`
//! compiles it.

type Decision = molten_fastpath_core::acceleration::compose::AccelerationDecision;
type Descriptor = molten_fastpath_core::acceleration::blueprint::AccelerationDescriptor;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Reason = crate::fabric_consistency::fastpath::shell::InactiveReason;
type Status = crate::fabric_consistency::fastpath::shell::FastPathStatusSnapshot;
type Mode = crate::fabric_consistency::fastpath::SelectionMode;

/// Start a service for `decision` on `descriptor` beside a fresh elected replica; report its status
/// and whether it created the fast-acceptance table.
async fn started(decision: &Decision, descriptor: Descriptor) -> (Status, bool) {
    let cluster = super::cluster::Cluster::elected().await;
    let storage = super::cluster::Storage::new();
    let service = super::cluster::start(
        decision,
        descriptor,
        &cluster.leader,
        (&storage, &super::cluster::ports::Recording::default()),
    );
    (service.status().expect("status"), storage.has_table())
}

/// The fixture composite admitted under `descriptor`.
fn composite(descriptor: &Descriptor) -> molten_fastpath_core::acceleration::compose::AdmittedComposite {
    match super::cluster::admit(descriptor) {
        Decision::Admitted(composite) => composite,
        other => panic!("the fixture descriptor must admit: {other:?}"),
    }
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[tokio::test]
async fn an_admitted_simulation_composite_never_runs_live() {
    let descriptor = super::cluster::descriptor(Mode::DeterministicSimulation, super::super::fixtures::ENVIRONMENT);
    let decision = Decision::Admitted(composite(&descriptor));
    let (status, has_table) = started(&decision, descriptor).await;
    assert_eq!(status.inactive_reason, Some(Reason::SelectionNotLiveHarness));
    assert!(!status.is_active);
    assert!(!has_table);
}

/// An inactive service hands each submission to the base replica and answers only once the base
/// log commits it.
// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[tokio::test]
async fn an_inactive_service_commits_submissions_on_the_original_path() {
    let mut cluster = super::cluster::Cluster::elected().await;
    let storage = super::cluster::Storage::new();
    let wire = super::cluster::ports::Recording::default();
    let mut service = super::cluster::start(&Decision::BaseOnly, base_descriptor(), &cluster.leader, (&storage, &wire));
    let operation = super::operation("session-a", 1);
    let request_ref = crate::fabric_consistency::fastpath::shell::request_ref(&operation).expect("request ref");
    let submission = crate::fabric_consistency::fastpath::shell::FastPathOperation {
        command: super::put(&operation, "k1"),
        operation,
        fencing_epoch: cluster.leader.state().profile.fencing_epoch,
    };
    let client = service.client();
    let pending = tokio::spawn(async move { client.submit(submission).await });
    tokio::task::yield_now().await;
    service.step(&mut cluster.leader).await.expect("proposing step");
    tokio::task::yield_now().await;
    let state = cluster.leader.state();
    assert!(state.log.iter().any(|entry| entry.request_ref == request_ref), "proposed to the base replica");
    assert!(!state.completed_requests.contains_key(&request_ref));
    assert!(!pending.is_finished(), "no answer before the base commits");
    cluster.route().await;
    service.step(&mut cluster.leader).await.expect("committing step");
    tokio::task::yield_now().await;
    assert!(cluster.leader.state().completed_requests.contains_key(&request_ref));
    assert!(pending.is_finished(), "the base commit answers the client");
    assert_eq!(pending.await.expect("submission task"), Outcome::Committed);
    assert_eq!(wire.sent(), 0);
    assert!(!storage.has_table());
}

fn base_descriptor() -> Descriptor {
    super::cluster::descriptor(Mode::DeterministicSimulation, super::super::fixtures::ENVIRONMENT)
}

molten_fastpath_core::with_loopback_harness! {
    fn loopback() -> Descriptor {
        super::cluster::descriptor(
            Mode::ExperimentalLoopbackHarness,
            molten_fastpath_core::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT,
        )
    }

    // r[verify molten.consensus.fast_path_acceleration.production_admission]
    // r[verify molten.consensus.fast_path_acceleration.nonclaims]
    // r[verify molten.consensus.fast_path_acceleration.evidence]
    #[tokio::test]
    async fn a_matching_loopback_composite_runs_live_beside_the_replica() {
        let cluster = super::cluster::Cluster::elected().await;
        let storage = super::cluster::Storage::new();
        let descriptor = loopback();
        let decision = super::cluster::admit(&descriptor);
        let non_claims = descriptor.non_claims.clone();
        let service = super::cluster::start(&decision, descriptor, &cluster.leader, (&storage, &super::cluster::ports::Recording::default()));
        let status = service.status().expect("status");
        assert!(status.is_active);
        assert_eq!(status.inactive_reason, None);
        assert!(storage.has_table());
        let config = service.node().expect("active node").config();
        assert_eq!(config.max_tracked_operations, crate::fabric_consistency::fastpath::shell::MAX_TRACKED_OPERATIONS);
        assert_eq!(config.max_tracked_operations, 65_536);
        assert!(!status.is_production_admitted);
        assert!(!non_claims.is_empty());
        assert_eq!(status.non_claims, non_claims);
        assert_eq!(status.evidence_records, 1);
        let entries = service.ledger().entries();
        let first = entries.first().map(|entry| &entry.record.payload);
        assert!(matches!(first, Some(molten_fastpath_core::acceleration::ledger::EvidencePayload::Admission(_))));
    }

    // r[verify molten.consensus.fast_path_acceleration.production_admission]
    #[tokio::test]
    async fn a_composite_for_another_group_or_engine_stays_inactive() {
        let descriptor = loopback();
        let admitted = composite(&descriptor);
        let mut membership = admitted.clone();
        membership.membership.remove(super::cluster::LEADER);
        membership.membership.insert("node-x".to_owned());
        let mut base = admitted.clone();
        base.base.implementation_ref = "blake3:another-live-raft-descriptor".to_owned();
        let mut acceleration = admitted;
        acceleration.acceleration.version = acceleration.acceleration.version.saturating_add(1);
        for mismatched in [membership, base, acceleration] {
            let (status, has_table) = started(&Decision::Admitted(mismatched), descriptor.clone()).await;
            assert_eq!(status.inactive_reason, Some(Reason::CompositeMismatch));
            assert!(!status.is_active);
            assert!(!has_table);
        }
    }

    // r[verify molten.consensus.fast_path_acceleration.profile]
    #[tokio::test]
    async fn a_fanout_bound_below_the_voters_stays_inactive() {
        let voters = u32::try_from(super::cluster::voters().len()).expect("voter count");
        for (fanout, reason) in [(voters.saturating_sub(1), Some(Reason::FanoutBelowReplicas)), (voters, None)] {
            let mut descriptor = loopback();
            descriptor.resources.max_fanout_per_attempt = fanout;
            let decision = super::cluster::admit(&descriptor);
            assert!(matches!(decision, Decision::Admitted(_)), "{decision:?}");
            let (status, has_table) = started(&decision, descriptor).await;
            assert_eq!(status.inactive_reason, reason, "fan-out {fanout}");
            assert_eq!(has_table, reason.is_none(), "fan-out {fanout}");
        }
    }
}
