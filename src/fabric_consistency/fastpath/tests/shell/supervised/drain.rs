//! Graceful drain and stop of the supervised service, and the typed supervision policy: a drain
//! refuses new work, lets pending work settle, and stops once it has or its timeout passes; a
//! stopped service cancels every later submission. Every invalid policy bound is named.

use super::super::cluster::Cluster;
use super::super::cluster::Recording;
use super::super::cluster::Storage;
use super::super::rig::Size;

type Decision = molten_fastpath_core::acceleration::compose::AccelerationDecision;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Phase = crate::fabric_consistency::fastpath::shell::SupervisionPhase;
type Issue = crate::fabric_consistency::fastpath::shell::SupervisionIssue;
type Policy = crate::fabric_consistency::fastpath::shell::SupervisionPolicy;
type Mutation = fn(&mut Policy);
type Mode = crate::fabric_consistency::fastpath::SelectionMode;

const RESTART_BOUND: u32 = crate::fabric_consistency::fastpath::shell::MAX_SUPERVISED_RESTARTS;

fn base_only_descriptor() -> molten_fastpath_core::acceleration::blueprint::AccelerationDescriptor {
    super::super::rig::descriptor(Size::Three, Mode::DeterministicSimulation, "simulation-environment")
}

// r[verify molten.consensus.long_running_service_bounds]
#[tokio::test]
async fn a_quiescent_drain_stops_on_its_next_tick_and_cancels_later_work() {
    let mut cluster = Cluster::elected().await;
    let (storage, wire) = (Storage::new(), Recording::default());
    let descriptor = base_only_descriptor();
    let mut supervisor = super::super::rig::supervise(&Decision::BaseOnly, &descriptor, &cluster, (&storage, &wire));
    supervisor.drain();
    assert!(matches!(supervisor.phase(), Phase::Draining { .. }));
    assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Stopped);
    let late = super::super::rig::pend(
        &supervisor,
        super::super::rig::submission(cluster.leader.state(), "session-a", 1, "k1"),
    );
    assert_eq!(late.await.expect("late task"), Outcome::Cancelled);
    assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Stopped);
    let status = supervisor.status().expect("status");
    assert_eq!(
        status.service.inactive_reason,
        Some(crate::fabric_consistency::fastpath::shell::InactiveReason::Stopped)
    );
}

// r[verify molten.consensus.long_running_service_bounds]
#[tokio::test]
async fn a_drain_refuses_new_work_and_stops_once_pending_work_settles() {
    let mut cluster = Cluster::elected().await;
    let (storage, wire) = (Storage::new(), Recording::default());
    let descriptor = base_only_descriptor();
    let mut supervisor = super::super::rig::supervise(&Decision::BaseOnly, &descriptor, &cluster, (&storage, &wire));
    let pending = super::super::rig::pend(
        &supervisor,
        super::super::rig::submission(cluster.leader.state(), "session-a", 1, "k1"),
    );
    tokio::task::yield_now().await;
    assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Running);
    supervisor.drain();
    let refused = super::super::rig::pend(
        &supervisor,
        super::super::rig::submission(cluster.leader.state(), "session-b", 1, "k2"),
    );
    tokio::task::yield_now().await;
    assert!(matches!(supervisor.tick(&mut cluster.leader).await, Phase::Draining { .. }), "work still pending");
    assert_eq!(refused.await.expect("refused task"), Outcome::Retryable);
    cluster.route().await;
    assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Stopped);
    assert_eq!(pending.await.expect("pending task"), Outcome::Committed);
}

// r[verify molten.consensus.long_running_service_bounds]
#[test]
fn the_supervision_policy_names_each_invalid_bound() {
    assert_eq!(super::super::rig::policy().issues(), Vec::new());
    assert!(super::super::rig::policy().validate().is_ok());
    let cases: [(Mutation, Issue); 6] = [
        (|policy| policy.max_restarts = RESTART_BOUND + 1, Issue::RestartBudgetUnbounded),
        (|policy| policy.restart_window = std::time::Duration::from_nanos(999), Issue::ZeroRestartWindow),
        (|policy| policy.initial_backoff = std::time::Duration::ZERO, Issue::ZeroBackoff),
        (|policy| policy.max_backoff = policy.initial_backoff / 2, Issue::BackoffInverted),
        (|policy| policy.backoff_multiplier = 0, Issue::ZeroMultiplier),
        (|policy| policy.drain_timeout = std::time::Duration::ZERO, Issue::ZeroDrainTimeout),
    ];
    for (mutate, issue) in cases {
        let mut policy = super::super::rig::policy();
        mutate(&mut policy);
        assert_eq!(policy.issues(), vec![issue]);
        let error = policy.validate().expect_err("an invalid policy is refused");
        assert!(error.to_string().contains(&issue.to_string()), "{error}");
    }
    let mut boundary = super::super::rig::policy();
    boundary.max_restarts = RESTART_BOUND;
    boundary.max_backoff = boundary.initial_backoff;
    assert_eq!(boundary.issues(), Vec::new(), "the bounds themselves are valid");
}

#[test]
fn the_backoff_multiplies_up_to_its_bound() {
    let policy = super::super::rig::policy();
    let backoffs: Vec<u64> = (1..=4).map(|failures| policy.backoff_ticks(failures)).collect();
    assert_eq!(backoffs, vec![100_000, 200_000, 400_000, 400_000]);
}

// r[verify molten.consensus.long_running_service_bounds]
#[tokio::test]
async fn an_invalid_policy_starts_nothing() {
    let cluster = Cluster::elected().await;
    let (storage, wire) = (Storage::new(), Recording::default());
    let descriptor = base_only_descriptor();
    let mut policy = super::super::rig::policy();
    policy.backoff_multiplier = 0;
    let bound = std::cell::Cell::new(0_usize);
    let factory = || {
        bound.set(bound.get() + 1);
        let clock = super::super::rig::scripted_clock;
        Ok(super::super::cluster::ports(
            descriptor.clone(),
            (&storage, &wire),
            super::super::FixedRoute::fast(),
            clock,
        ))
    };
    let started = crate::fabric_consistency::fastpath::shell::FastPathSupervisor::start(
        &Decision::BaseOnly,
        &cluster.leader,
        policy,
        factory,
    );
    assert!(started.is_err());
    assert_eq!(bound.get(), 0, "no port is bound for an invalid policy");
}

molten_fastpath_core::with_loopback_harness! {
    // r[verify molten.consensus.long_running_service_bounds]
    #[tokio::test]
    async fn a_drain_that_cannot_settle_stops_at_its_timeout() {
        let mut cluster = Cluster::elected().await;
        let (storage, wire) = (Storage::new(), Recording::default());
        let environment = molten_fastpath_core::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT;
        let descriptor = super::super::rig::descriptor(Size::Three, Mode::ExperimentalLoopbackHarness, environment);
        let decision = super::super::rig::admit_descriptor(&descriptor, cluster.leader.state());
        let mut supervisor = super::super::rig::supervise(&decision, &descriptor, &cluster, (&storage, &wire));
        assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Running);
        let held = super::super::rig::pend(&supervisor, super::super::rig::submission(cluster.leader.state(), "session-a", 1, "k1"));
        tokio::task::yield_now().await;
        assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Running);
        supervisor.drain();
        assert!(matches!(supervisor.tick(&mut cluster.leader).await, Phase::Draining { .. }));
        assert!(!held.is_finished(), "held work keeps the drain open");
        super::super::rig::advance(super::super::rig::DRAIN_TIMEOUT);
        assert_eq!(supervisor.tick(&mut cluster.leader).await, Phase::Stopped);
        assert_eq!(held.await.expect("held task"), Outcome::Uncertain);
        assert!(!supervisor.status().expect("status").service.is_active);
    }
}
