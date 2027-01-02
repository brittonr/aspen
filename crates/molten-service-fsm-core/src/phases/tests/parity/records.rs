//! Parity fixtures for scope-cleanup, monitor and supervisor receipts, service assertions, probes
//! and backoff profiles.

use super::transitions::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn push_cleanup(refs: &mut Refs, name: &str, input: &ScopeCleanupInput<'_>) {
    let receipt = scope_cleanup_receipt(input).expect("cleanup receipt");
    refs.push((format!("cleanup.{name}.{}", receipt.decision), receipt.receipt_ref));
}

fn populated_state() -> RuntimeState {
    let mut state = RuntimeState::new(1);
    let ready = RuntimeValue::string("service.ready");
    let actor = "actor-1".to_owned();
    state.apply_step(&RuntimeStep::Observe {
        actor: actor.clone(),
        pattern: ready.clone(),
    });
    state.apply_step(&RuntimeStep::Assert {
        actor: actor.clone(),
        value: ready.clone(),
    });
    state.apply_step(&RuntimeStep::Send {
        from: actor,
        to: "actor-2".to_owned(),
        body: ready,
    });
    state
}

pub(crate) fn cleanup_refs(refs: &mut Refs) {
    let mut state = populated_state();
    let before = state.snapshot();
    let cleanup = state.cleanup_actor_scope("actor-1");
    let after = state.snapshot();
    let evidence = [cref(b"cleanup-evidence")];
    let live_refs = [cref(b"live-ref")];
    let full = ScopeCleanupInput {
        entity_kind: EntityKind::Service,
        entity_id: "actor-1",
        cause: "stop",
        before: &before,
        after_cleanup: &after,
        cleanup: &cleanup,
        live_ref_refs: &live_refs,
        resource_refs: &[],
        evidence_refs: &evidence,
        logical_step: 5,
    };
    push_cleanup(refs, "full", &full);
    let second = state.cleanup_actor_scope("actor-1");
    let idempotent = ScopeCleanupInput {
        before: &after,
        cleanup: &second,
        evidence_refs: &[],
        logical_step: 6,
        ..full
    };
    push_cleanup(refs, "idempotent", &idempotent);
    let stale = RuntimeScopeCleanup {
        actor: "actor-1".to_owned(),
        assertion_refs: vec![cref(b"stale-assertion")],
        observer_refs: Vec::new(),
        message_refs: Vec::new(),
        cause: RuntimeTurnCause::Cleanup,
    };
    let stale_input = ScopeCleanupInput {
        cause: "stale-cleanup",
        cleanup: &stale,
        logical_step: 7,
        ..idempotent
    };
    push_cleanup(refs, "stale", &stale_input);
    let non_owned = ScopeCleanupInput {
        entity_id: "service:backend",
        cause: "wrong-owner",
        evidence_refs: &[],
        logical_step: 8,
        ..full
    };
    push_cleanup(refs, "non-owned", &non_owned);
    assert_eq!(cleanup.actor, "actor-1");
    assert!(second.assertion_refs.is_empty());
}

pub(crate) fn monitor_refs(refs: &mut Refs) {
    let failure = cref(b"child-failure");
    let policy = [cref(b"monitor-policy")];
    let evidence = [cref(b"monitor-evidence")];
    for (name, policy_refs) in [("pass", &policy[..]), ("no-policy", &[][..])] {
        let receipt = monitor_receipt(&MonitorInput {
            observer_id: "monitor-1",
            child_id: "child-1",
            child_failure_ref: &failure,
            policy_refs,
            evidence_refs: &evidence,
            logical_step: 9,
        })
        .expect("monitor");
        refs.push((format!("monitor.{name}.{}", receipt.decision), receipt.receipt_ref));
    }
}

pub(crate) fn supervisor_refs(refs: &mut Refs) {
    let failure = cref(b"child-failure");
    let evidence = [cref(b"supervisor-evidence")];
    let cases = [
        ("one-for-one", RestartStrategy::OneForOne, None, 0),
        ("never", RestartStrategy::Never, None, 0),
        (
            "bounded",
            RestartStrategy::Bounded,
            Some(RestartWindow {
                start_step: 0,
                end_step: 20,
                max_restarts: 2,
            }),
            1,
        ),
        (
            "exhausted",
            RestartStrategy::Bounded,
            Some(RestartWindow {
                start_step: 0,
                end_step: 20,
                max_restarts: 2,
            }),
            2,
        ),
        (
            "outside",
            RestartStrategy::Bounded,
            Some(RestartWindow {
                start_step: 0,
                end_step: 5,
                max_restarts: 2,
            }),
            0,
        ),
        ("no-window", RestartStrategy::Bounded, None, 0),
    ];
    for (name, strategy, restart_window, restart_count_in_window) in cases {
        let policy = SupervisorPolicy {
            supervisor_id: "sup".to_owned(),
            strategy,
            restart_window,
            policy_refs: vec![cref(b"supervisor-policy")],
        };
        let receipt = supervisor_decision_receipt(&SupervisorDecisionInput {
            policy: &policy,
            child_id: "child",
            child_failure_ref: &failure,
            restart_count_in_window,
            logical_step: 10,
            evidence_refs: &evidence,
        })
        .expect("supervisor");
        refs.push((format!("supervisor.{name}.{}", receipt.decision), receipt.receipt_ref));
    }
    assert!(!failure.is_empty());
    assert!(!refs.is_empty());
}

const ASSERTION_KINDS: [AssertionKind; 7] = [
    AssertionKind::Demand,
    AssertionKind::Ready,
    AssertionKind::Failure,
    AssertionKind::Dependency,
    AssertionKind::ExposedRef,
    AssertionKind::Restart,
    AssertionKind::Stop,
];

pub(crate) fn assertion_refs(refs: &mut Refs) {
    let evidence = [cref(b"readiness-evidence")];
    let manifest = cref(b"service-manifest");
    for kind in ASSERTION_KINDS {
        let bare = lifecycle_assertion("service:frontend", kind, None, &evidence).expect("assertion");
        refs.push((format!("service-assertion.{}.none", kind.as_str()), bare.value_ref().to_owned()));
        let target = lifecycle_assertion("service:frontend", kind, Some(&manifest), &[]).expect("assertion");
        refs.push((format!("service-assertion.{}.target", kind.as_str()), target.value_ref().to_owned()));
    }
    let demand = cref(b"service-demand");
    let dependency = cref(b"database-ready");
    let ready = AssertionSet::from_values(vec![StateAssertion::Started, StateAssertion::Ready]).expect("ready set");
    let evaluation = evaluate_demand(&DemandEvaluationInput {
        service_id: "service:frontend",
        demand_ref: &demand,
        manifest_ref: &manifest,
        dependencies: &[DependencyInput {
            dependency_ref: &dependency,
            requirement: LifecycleRequirement::Ready,
            assertions: &ready,
        }],
        authority_refs: &[cref(b"service-authority")],
        resource_refs: &[cref(b"service-resource")],
        evidence_refs: &[cref(b"service-evidence")],
    })
    .expect("evaluation");
    let readiness = evaluation.readiness_assertion.expect("readiness assertion");
    assert_eq!(evaluation.decision, "pass");
    assert!(!readiness.value_ref().is_empty());
    refs.push(("service-demand.readiness".to_owned(), readiness.value_ref().to_owned()));
}

pub(crate) fn probe_refs(refs: &mut Refs) {
    let probe = LifecycleProbe {
        kind: ProbeKind::Readiness,
        success: true,
        observed_generation: 1,
        probe_evidence_ref: cref(b"probe-ev"),
        status_condition_ref: Some(cref(b"status-ref")),
        policy_refs: vec![cref(b"probe-policy")],
    };
    refs.push(("probe.readiness".to_owned(), probe_ref(&probe)));
    let shutdown = LifecycleProbe {
        kind: ProbeKind::GracefulShutdown,
        success: false,
        status_condition_ref: None,
        ..probe
    };
    refs.push(("probe.shutdown".to_owned(), probe_ref(&shutdown)));
    let profile = BackoffProfile {
        name: "default".to_owned(),
        initial_delay_ms: 100,
        max_delay_ms: 10_000,
        multiplier: 2.25,
        max_attempts: 5,
    };
    assert_eq!(profile.max_attempts, 5);
    assert!(!refs.is_empty());
    refs.push(("backoff.default".to_owned(), backoff_ref(&profile)));
}
