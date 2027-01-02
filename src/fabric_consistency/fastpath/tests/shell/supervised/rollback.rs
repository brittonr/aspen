//! Rollback, aggregate evidence, and routing from measured telemetry at the service: disabling a
//! service, directly or as the operator's rollback effect through its supervisor, falls back to the
//! original path and appends a rollback record the offline verifier accepts, a forged or flipped
//! rollback record fails verification, an aggregate window carries the latency the time port
//! measured, and a helm-routed leader attempts the fast path only once its measured telemetry is
//! fresh.

type Decision = molten_fastpath_core::acceleration::compose::SelectionDecision;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Payload = molten_fastpath_core::acceleration::ledger::EvidencePayload;
type Posture = molten_fastpath_core::acceleration::blueprint::EnablementPosture;
type DisableEvidence = molten_fastpath_core::acceleration::ledger::RollbackEvidence;
type Reason = crate::fabric_consistency::fastpath::shell::InactiveReason;
type RunIssue = crate::fabric_consistency::fastpath::shell::RunIssue;
type Mode = crate::fabric_consistency::fastpath::SelectionMode;

fn disable_evidence(reason_ref: &str, to: Posture) -> DisableEvidence {
    DisableEvidence {
        rollback_posture_ref: "disable-acceleration-v1".to_owned(),
        reason_ref: reason_ref.to_owned(),
        from: Posture::Enabled,
        to,
    }
}

fn path(value: &str) -> molten_node_host::node_state::RelativePath {
    molten_node_host::node_state::RelativePath::parse(value).expect("run path")
}

/// Rewrite the run manifest over `refs`, as the shell writes it, so only the records' own checks
/// can catch a forged record.
fn write_manifest(storage: &molten_node_host::node_state::Scope, refs: &[String]) {
    let resources = super::super::resources();
    let ledger_ref =
        crate::fabric_consistency::fastpath::shell::ledger_ref(refs.iter().map(String::as_str)).expect("ledger ref");
    let manifest = crate::codec::record("fastpath-evidence-run-v1", vec![
        crate::codec::string(crate::fabric_consistency::fastpath::shell::FAST_PATH_RUN_SCHEMA),
        crate::codec::record("resource-envelope", vec![
            crate::codec::u64_value(u64::from(resources.max_inflight_fast_attempts)),
            crate::codec::u64_value(u64::from(resources.max_recovery_set)),
            crate::codec::u64_value(u64::from(resources.max_fanout_per_attempt)),
        ]),
        crate::codec::sequence(refs.iter().map(String::as_str).map(crate::codec::string).collect()),
        crate::codec::string(&ledger_ref),
        crate::codec::false_value(),
    ]);
    let bytes = crate::codec::canonical_bytes(&manifest).expect("manifest bytes");
    storage.write(&path("fastpath-evidence/manifest.preserves"), &bytes).expect("manifest");
}

/// An inactive service beside a fresh elected replica, and that replica's cluster.
async fn base_only()
-> (super::super::cluster::ReplicaSet, super::super::cluster::Service, super::super::cluster::Storage) {
    let cluster = super::super::cluster::ReplicaSet::elected().await;
    let storage = super::super::cluster::Storage::new();
    let descriptor =
        super::rig::descriptor(super::rig::Size::Three, Mode::DeterministicSimulation, "simulation-environment");
    let service = super::super::cluster::start(
        &Decision::BaseOnly,
        descriptor,
        &cluster.leader,
        (&storage, &super::super::cluster::ports::Recording::default()),
    );
    (cluster, service, storage)
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[tokio::test]
async fn the_verifier_accepts_a_disable_record_and_rejects_a_forged_or_flipped_one() {
    let (_cluster, mut service, storage) = base_only().await;
    let rollback_ref =
        service.disable(&disable_evidence("operator-rollback-drill", Posture::Disabled)).expect("rollback");
    let entries = service.ledger().entries();
    assert_eq!(entries.last().map(|entry| entry.record_ref.clone()), Some(rollback_ref));
    let scope = storage.scope();
    crate::fabric_consistency::fastpath::shell::write_run(&scope, service.ledger()).expect("write run");
    let accepted = crate::fabric_consistency::fastpath::shell::check_run(&scope).expect("verify run");
    assert!(accepted.is_valid(), "{:?}", accepted.issues);
    let mut forged = entries[1].record.clone();
    let Payload::Rollback(evidence) = &mut forged.payload else {
        panic!("the second record is the rollback");
    };
    evidence.to = Posture::Enabled;
    let (bytes, forged_ref) = crate::fabric_consistency::fastpath::shell::record_identity(&forged).expect("identity");
    scope.write(&path("fastpath-evidence/record-0001.preserves"), &bytes).expect("forge");
    write_manifest(&scope, &[entries[0].record_ref.clone(), forged_ref]);
    let forgery = crate::fabric_consistency::fastpath::shell::check_run(&scope).expect("verify run");
    let rollback_issue = molten_fastpath_core::acceleration::ledger::EvidenceIssue::RollbackEnables;
    assert_eq!(forgery.issues, vec![RunIssue::Rollback(1, rollback_issue)]);
    let mut flipped = bytes;
    let last = flipped.len() - 1;
    flipped[last] ^= 1;
    scope.write(&path("fastpath-evidence/record-0001.preserves"), &flipped).expect("flip");
    let tampered = crate::fabric_consistency::fastpath::shell::check_run(&scope).expect("verify run");
    assert_eq!(tampered.issues, vec![RunIssue::RecordRefMismatch(1)]);
}

/// A rollback whose record the ledger refuses still rolls the service back.
// r[verify molten.consensus.fast_path_acceleration.evidence]
#[tokio::test]
async fn a_refused_disable_record_still_reverts_to_the_original_path() {
    let (mut cluster, mut service, _storage) = base_only().await;
    for refused in [
        disable_evidence("", Posture::Disabled),
        disable_evidence("operator-rollback-drill", Posture::Enabled),
    ] {
        assert!(service.disable(&refused).is_err(), "{refused:?}");
    }
    assert_eq!(service.ledger().refused(), 2);
    assert_eq!(service.status().expect("status").inactive_reason, Some(Reason::RolledBack));
    let operation = super::rig::submission(cluster.leader.state(), super::rig::PutSpec {
        session: "session-a",
        sequence: 1,
        key: "k1",
    });
    assert_eq!(super::super::cluster::submit(&mut service, &mut cluster, operation).await, Outcome::Committed);
}

molten_fastpath_core::with_loopback_harness! {
    fn loopback() -> (molten_fastpath_core::acceleration::blueprint::ProfileDescriptor, Decision) {
        let environment = molten_fastpath_core::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT;
        let descriptor = super::rig::descriptor(super::rig::Size::Three, Mode::ExperimentalLoopbackHarness, environment);
        let decision = super::rig::admit_descriptor(&descriptor, &super::rig::Size::Three.state());
        assert!(matches!(decision, Decision::Admitted(_)), "{decision:?}");
        (descriptor, decision)
    }

    /// One fast commit through three live services: the aggregate window carries the fast and
    /// base latency the scripted time port measured, and the leader reports its routing.
    // r[verify molten.consensus.fast_path_acceleration.evidence]
    // r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
    #[tokio::test]
    async fn an_aggregate_window_carries_the_latency_the_time_port_measured() {
        let (descriptor, decision) = loopback();
        let mut mesh = super::mesh::PeerGroup::start(&decision, &descriptor, |_| super::super::FixedRoute::fast());
        mesh.settle().await;
        let step = std::time::Duration::from_millis(2);
        let operation = super::rig::submission(mesh.leader_state(), super::rig::PutSpec { session: "session-a", sequence: 1, key: "k1" });
        assert_eq!(mesh.submit(operation, step).await, Outcome::Committed);
        mesh.settle().await;
        let status = mesh.leader().status().expect("status");
        assert_eq!(status.counters.fast_commits, 1, "{status:?}");
        assert!(status.route.is_some_and(|route| route.attempts_fast_path()));
        mesh.leader_mut().record_aggregate("window-1").expect("aggregate").expect("recorded");
        let Some(Payload::AggregateHealth(window)) = mesh.leader().ledger().entries().last().map(|entry| entry.record.payload.clone()) else {
            panic!("the aggregate window is the latest record");
        };
        let step_micros = u64::try_from(step.as_micros()).expect("step");
        assert_eq!(window.fast_commits, 1);
        assert_eq!(window.fast_latency.samples, 1);
        assert_eq!(window.fast_latency.p50_micros.checked_rem(step_micros), Some(0), "{window:?}");
        assert!(window.fast_latency.p50_micros >= step_micros, "{window:?}");
        assert_eq!(window.base_latency.samples, 1);
        assert!(window.base_latency.p50_micros >= window.fast_latency.p50_micros, "{window:?}");
        assert!(window.last_tick > window.first_tick);
    }

    /// Disabling a running service drops its node, keeps serving on the original path, and the
    /// run directory with its rollback record verifies offline.
    // r[verify molten.consensus.fast_path_acceleration.evidence]
    // r[verify molten.consensus.fast_path_acceleration.dual_path]
    #[tokio::test]
    async fn disabling_a_live_service_rolls_back_to_the_original_path() {
        let (descriptor, decision) = loopback();
        let mut mesh = super::mesh::PeerGroup::start(&decision, &descriptor, |_| super::super::FixedRoute::fast());
        mesh.settle().await;
        let step = std::time::Duration::from_millis(2);
        let first = super::rig::submission(mesh.leader_state(), super::rig::PutSpec { session: "session-a", sequence: 1, key: "k1" });
        assert_eq!(mesh.submit(first, step).await, Outcome::Committed);
        let rollback = DisableEvidence {
            rollback_posture_ref: descriptor.rollback_posture_ref.clone(),
            ..disable_evidence("operator-rollback-drill", Posture::Disabled)
        };
        mesh.leader_mut().disable(&rollback).expect("rollback record");
        let status = mesh.leader().status().expect("status");
        assert_eq!((status.is_active, status.inactive_reason), (false, Some(Reason::RolledBack)));
        let second = super::rig::submission(mesh.leader_state(), super::rig::PutSpec { session: "session-a", sequence: 2, key: "k2" });
        assert_eq!(mesh.submit(second, step).await, Outcome::Committed, "the original path still commits");
        assert_eq!(mesh.leader().status().expect("status").counters.fast_commits, 0, "no node, no fast commit");
        let run = super::super::cluster::Storage::new();
        crate::fabric_consistency::fastpath::shell::write_run(&run.scope(), mesh.leader().ledger()).expect("write");
        let verification = crate::fabric_consistency::fastpath::shell::check_run(&run.scope()).expect("verify");
        assert!(verification.is_valid(), "{:?}", verification.issues);
        let is_rolled_back = mesh.leader().ledger().entries().iter().any(|entry| matches!(entry.record.payload, Payload::Rollback(_)));
        assert!(is_rolled_back);
    }

    /// A rolled-back supervised service is never restarted.
    // r[verify molten.consensus.fast_path_acceleration.evidence]
    #[tokio::test]
    async fn a_rolled_back_supervisor_never_restarts() {
        let mut cluster = super::super::cluster::ReplicaSet::elected().await;
        let (storage, wire) = (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
        let (descriptor, decision) = loopback();
        let mut supervisor = super::rig::supervise(&decision, &descriptor, &cluster, (&storage, &wire));
        supervisor.disable(&disable_evidence("operator-rollback-drill", Posture::Disabled)).expect("rollback");
        type Phase = crate::fabric_consistency::fastpath::shell::OverseerPhase;
        super::rig::advance(super::rig::RESTART_WINDOW);
        assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::RolledBack);
        let status = supervisor.status().expect("status");
        assert_eq!((status.restarts, status.service.is_active), (0, false));
        let operation = super::rig::submission(cluster.leader.state(), super::rig::PutSpec { session: "session-a", sequence: 1, key: "k1" });
        assert_eq!(super::rig::submit(&mut supervisor, &mut cluster, operation).await, Outcome::Committed);
    }

    /// An operator disable executed through the supervisor, as the operator's rollback effect,
    /// rolls the live service back and appends the rollback record the offline verifier accepts.
    // r[verify molten.consensus.fast_path_acceleration.evidence]
    #[tokio::test]
    async fn an_operator_disable_through_the_overseer_appends_a_verified_record() {
        let cluster = super::super::cluster::ReplicaSet::elected().await;
        let (storage, wire) = (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
        let (descriptor, decision) = loopback();
        let mut supervisor = super::rig::supervise(&decision, &descriptor, &cluster, (&storage, &wire));
        assert!(supervisor.status().expect("status").service.is_active);
        let posture = crate::fabric_consistency::AccelerationPosture::of(&descriptor);
        let preflight = crate::fabric_consistency::plan_disable_acceleration(
            &posture,
            crate::fabric_consistency::PreflightMode::Apply,
            "operator-rollback-drill",
        )
        .expect("disable preflight");
        let execution = crate::fabric_consistency::execute_acceleration_action(&preflight, &mut supervisor)
            .expect("operator disable");
        assert_eq!(execution.status, crate::fabric_consistency::ExecutionStatus::Applied);
        let status = supervisor.status().expect("status");
        assert_eq!(status.phase, crate::fabric_consistency::fastpath::shell::OverseerPhase::RolledBack);
        assert_eq!((status.service.is_active, status.service.inactive_reason), (false, Some(Reason::RolledBack)));
        let entry = supervisor.service().ledger().entries().last().expect("rollback record");
        assert_eq!(execution.effect_ref.as_deref(), Some(entry.record_ref.as_str()));
        let crate::fabric_consistency::AccelerationSubject::Disable(planned) = &preflight.subject else {
            panic!("a disable preflight carries its rollback");
        };
        assert_eq!(entry.record.payload, Payload::Rollback(planned.clone()));
        let run = super::super::cluster::Storage::new();
        crate::fabric_consistency::fastpath::shell::write_run(&run.scope(), supervisor.service().ledger()).expect("write");
        let verification = crate::fabric_consistency::fastpath::shell::check_run(&run.scope()).expect("verify");
        assert!(verification.is_valid(), "{:?}", verification.issues);
    }

    /// A helm-routed leader routes original-only while health or base-latency telemetry is
    /// missing, probes the fast path once its own measurements make the window fresh, and goes
    /// back to original-only when that telemetry goes stale.
    // r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
    #[tokio::test]
    async fn a_helm_routed_leader_attempts_fast_only_on_fresh_measured_telemetry() {
        type Missing = super::gauges::Missing;
        type Reason = molten_fastpath_core::acceleration::helm::RouteReason;
        type Kind = molten_fastpath_core::acceleration::helm::TelemetryKind;
        let (descriptor, decision) = loopback();
        let mut mesh = super::mesh::PeerGroup::start(&decision, &descriptor, |_| super::gauges::router(Missing::OriginalOnly));
        mesh.settle().await;
        let step = std::time::Duration::from_millis(2);
        let mut reasons = Vec::with_capacity(4);
        for sequence in 1..=4 {
            let key = format!("k{sequence}");
            let operation = super::rig::submission(mesh.leader_state(), super::rig::PutSpec { session: "session-a", sequence, key: &key });
            assert_eq!(mesh.submit(operation, step).await, Outcome::Committed);
            reasons.push(mesh.leader().status().expect("status").route.map(|route| route.reason));
        }
        let missing = |kind| Some(Reason::MissingTelemetry(kind));
        assert_eq!(reasons, vec![missing(Kind::Health), missing(Kind::BaseLatency), Some(Reason::Probe), Some(Reason::Probe)]);
        assert!(mesh.leader().status().expect("status").counters.fast_commits >= 1, "a probe committed fast");
        super::rig::advance(std::time::Duration::from_secs(1));
        let stale = super::rig::submission(mesh.leader_state(), super::rig::PutSpec { session: "session-a", sequence: 5, key: "k5" });
        assert_eq!(mesh.submit(stale, step).await, Outcome::Committed);
        let route = mesh.leader().status().expect("status").route.expect("routed");
        assert_eq!(route.reason, Reason::MissingTelemetry(Kind::Health), "stale telemetry");
        assert!(!route.attempts_fast_path());
    }
}
