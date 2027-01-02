//! Supervision beside a scoped live replica: a failed shell falls back to the original path at
//! once and never blocks base Raft, restarts from its durable table after the policy's backoff,
//! and stays original-only once more failures land in the restart window than the budget allows.

type Decision = molten_fastpath_core::acceleration::compose::SelectionDecision;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Phase = crate::fabric_consistency::fastpath::shell::OverseerPhase;
type Reason = crate::fabric_consistency::fastpath::shell::InactiveReason;
type Mode = crate::fabric_consistency::fastpath::SelectionMode;

fn request_ref(operation: &crate::fabric_consistency::fastpath::shell::FastPathOperation) -> String {
    crate::fabric_consistency::fastpath::shell::request_ref(&operation.operation).expect("request ref")
}

/// An inactive supervised service is the original path: it commits through the base replica and
/// never opens a table or polls the fast-path wire.
// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[tokio::test]
async fn an_inactive_overseen_service_serves_the_original_path() {
    let mut cluster = super::super::cluster::ReplicaSet::elected().await;
    let (storage, wire) = (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
    let descriptor =
        super::rig::descriptor(super::rig::Size::Three, Mode::DeterministicSimulation, "simulation-environment");
    let mut supervisor = super::rig::supervise(&Decision::BaseOnly, &descriptor, &cluster, (&storage, &wire));
    let operation = super::rig::submission(cluster.leader.state(), super::rig::PutSpec {
        session: "session-a",
        sequence: 1,
        key: "k1",
    });
    let committed = request_ref(&operation);
    assert_eq!(super::rig::submit(&mut supervisor, &mut cluster, operation).await, Outcome::Committed);
    assert!(cluster.committed().contains(&committed));
    let status = supervisor.status().expect("status");
    assert_eq!(status.phase, Phase::Running);
    assert_eq!(status.service.inactive_reason, Some(Reason::NotAdmitted));
    assert_eq!((wire.polled(), wire.sent()), (0, 0));
    assert!(!storage.has_table());
}

molten_fastpath_core::with_loopback_harness! {
    fn loopback(cluster: &super::super::cluster::ReplicaSet) -> (molten_fastpath_core::acceleration::blueprint::ProfileDescriptor, Decision) {
        let environment = molten_fastpath_core::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT;
        let descriptor = super::rig::descriptor(super::rig::Size::Three, Mode::ExperimentalLoopbackHarness, environment);
        let decision = super::rig::admit_descriptor(&descriptor, cluster.leader.state());
        assert!(matches!(decision, Decision::Admitted(_)), "{decision:?}");
        (descriptor, decision)
    }

    // r[verify molten.consensus.fast_path_acceleration.dual_path]
    // r[verify molten.consensus.long_running_service_bounds]
    #[tokio::test]
    async fn a_crashed_runtime_falls_back_at_once_and_reopens_after_its_backoff() {
        let mut cluster = super::super::cluster::ReplicaSet::elected().await;
        let (storage, wire) = (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
        let (descriptor, decision) = loopback(&cluster);
        let mut supervisor = super::rig::supervise(&decision, &descriptor, &cluster, (&storage, &wire));
        assert!(supervisor.status().expect("status").service.is_active);
        assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Running, "the shell takes the leadership");
        let held = super::rig::pend(&supervisor, super::rig::submission(cluster.leader.state(), super::rig::PutSpec { session: "session-a", sequence: 1, key: "k1" }));
        tokio::task::yield_now().await;
        assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Running);
        assert!(!held.is_finished(), "the live shell holds work until its recovery resumes");
        wire.set_failing(true);
        let restart_tick = match supervisor.tick(&mut cluster.leader).await {
            Phase::BackingOff { restart_tick } => restart_tick,
            other => panic!("a failed shell backs off: {other:?}"),
        };
        assert_eq!(held.await.expect("held task"), Outcome::Uncertain, "the live shell's pending work");
        let status = supervisor.status().expect("status");
        assert_eq!(status.service.inactive_reason, Some(Reason::ShellFailed));
        assert!(status.last_failure.as_deref().is_some_and(|failure| failure.contains("injected")));
        wire.set_failing(false);
        let fallback = super::rig::submission(cluster.leader.state(), super::rig::PutSpec { session: "session-a", sequence: 2, key: "k2" });
        let committed = request_ref(&fallback);
        assert_eq!(super::rig::submit(&mut supervisor, &mut cluster, fallback).await, Outcome::Committed);
        assert!(cluster.committed().contains(&committed), "the base replica committed on the original path");
        assert_eq!(supervisor.phase(), Phase::BackingOff { restart_tick }, "no restart before the backoff");
        super::rig::advance(super::rig::BACKOFF);
        assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Running);
        let restarted = supervisor.status().expect("status");
        assert!(restarted.service.is_active);
        assert_eq!((restarted.restarts, restarted.failures), (1, 1));
        assert!(storage.has_table(), "the restarted shell reopened its durable table");
    }

    // r[verify molten.consensus.fast_path_acceleration.dual_path]
    // r[verify molten.consensus.long_running_service_bounds]
    #[tokio::test]
    async fn an_exhausted_reopen_budget_stays_original_only() {
        let mut cluster = super::super::cluster::ReplicaSet::elected().await;
        let (storage, wire) = (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
        let (descriptor, decision) = loopback(&cluster);
        let mut supervisor = super::rig::supervise(&decision, &descriptor, &cluster, (&storage, &wire));
        wire.set_failing(true);
        let max_phases = usize::try_from(super::rig::MAX_RESTARTS).map_or(1, |count| count.saturating_add(1));
        let mut phases = Vec::with_capacity(max_phases);
        phases.push(supervisor.tick(&mut cluster.leader).await);
        for _ in 0..super::rig::MAX_RESTARTS {
            super::rig::advance(super::rig::RESTART_WINDOW / 20);
            phases.push(supervisor.tick(&mut cluster.leader).await);
        }
        assert!(matches!(phases[..], [Phase::BackingOff { .. }, Phase::BackingOff { .. }, Phase::Exhausted]), "{phases:?}");
        let status = supervisor.status().expect("status");
        assert_eq!((status.restarts, status.failures), (2, 3));
        assert_eq!(status.service.inactive_reason, Some(Reason::RestartBudgetExhausted));
        wire.set_failing(false);
        super::rig::advance(super::rig::RESTART_WINDOW * 2);
        let operation = super::rig::submission(cluster.leader.state(), super::rig::PutSpec { session: "session-a", sequence: 1, key: "k1" });
        assert_eq!(super::rig::submit(&mut supervisor, &mut cluster, operation).await, Outcome::Committed);
        let after = supervisor.status().expect("status");
        assert_eq!((after.phase, after.restarts), (Phase::Exhausted, 2), "an exhausted budget never restarts");
        assert!(!after.service.is_active);
    }

    // r[verify molten.consensus.long_running_service_bounds]
    #[tokio::test]
    async fn failures_spread_beyond_the_backoff_window_never_exhaust_the_budget() {
        let mut cluster = super::super::cluster::ReplicaSet::elected().await;
        let (storage, wire) = (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
        let (descriptor, decision) = loopback(&cluster);
        let mut supervisor = super::rig::supervise(&decision, &descriptor, &cluster, (&storage, &wire));
        for _ in 0..=super::rig::MAX_RESTARTS + 1 {
            wire.set_failing(true);
            assert!(matches!(supervisor.tick(&mut cluster.leader).await, Phase::BackingOff { .. }));
            wire.set_failing(false);
            super::rig::advance(super::rig::RESTART_WINDOW);
            assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Running);
        }
        let status = supervisor.status().expect("status");
        assert_eq!(status.failures, u64::from(super::rig::MAX_RESTARTS) + 2);
        assert_eq!(status.failures_in_window, 1);
    }

    /// A restart whose ports cannot be bound is a failure too, and counts against the budget.
    // r[verify molten.consensus.long_running_service_bounds]
    #[tokio::test]
    async fn restarts_that_cannot_bind_their_ports_exhaust_the_budget() {
        let mut cluster = super::super::cluster::ReplicaSet::elected().await;
        let (storage, wire) = (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
        let (descriptor, decision) = loopback(&cluster);
        let is_binding_failing = std::cell::Cell::new(false);
        let factory = || {
            if is_binding_failing.get() {
                return Err(crate::failures::Failure::invalid_harness("injected port binding failure"));
            }
            let clock = super::rig::scripted_clock;
            Ok(super::super::cluster::ports(descriptor.clone(), (&storage, &wire), super::super::FixedRoute::fast(), clock))
        };
        let mut supervisor = crate::fabric_consistency::fastpath::shell::FastPathOverseer::start(
            &decision,
            &cluster.leader,
            super::rig::policy(),
            factory,
        )
        .expect("supervised start");
        wire.set_failing(true);
        assert!(matches!(supervisor.tick(&mut cluster.leader).await, Phase::BackingOff { .. }));
        wire.set_failing(false);
        is_binding_failing.set(true);
        for _ in 0..super::rig::MAX_RESTARTS {
            super::rig::advance(super::rig::RESTART_WINDOW / 20);
            let _phase = supervisor.tick(&mut cluster.leader).await;
        }
        let status = supervisor.status().expect("status");
        assert_eq!((status.phase, status.restarts), (Phase::Exhausted, 0));
        assert!(status.last_failure.as_deref().is_some_and(|failure| failure.contains("port binding")));
    }
}
