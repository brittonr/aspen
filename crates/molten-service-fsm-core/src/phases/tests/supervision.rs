//! Supervisor decisions, monitors, probes and restart governance.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn policy(strategy: RestartStrategy, restart_window: Option<RestartWindow>) -> SupervisorPolicy {
    SupervisorPolicy {
        supervisor_id: "sup".to_owned(),
        strategy,
        restart_window,
        policy_refs: vec![content_ref_from_bytes(b"supervisor-policy")],
    }
}

struct DecideStep {
    restart_count_in_window: u64,
    logical_step: u64,
}

fn decide(policy: &SupervisorPolicy, step: DecideStep) -> SupervisorDecisionReceipt {
    let failure_ref = content_ref_from_bytes(b"child-failure");
    supervisor_decision_receipt(&SupervisorDecisionInput {
        policy,
        child_id: "child",
        child_failure_ref: &failure_ref,
        restart_count_in_window: step.restart_count_in_window,
        logical_step: step.logical_step,
        evidence_refs: &[],
    })
    .expect("supervisor decision")
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn supervisor_restart_strategies_and_windows_are_deterministic() {
    let restart = decide(&policy(RestartStrategy::OneForOne, None), DecideStep {
        restart_count_in_window: 0,
        logical_step: 10,
    });
    assert_eq!(restart.decision, "restart");
    assert!(restart.diagnostics.is_empty());

    let bounded_window = Some(RestartWindow {
        start_step: 0,
        end_step: 20,
        max_restarts: 2,
    });
    let denied = decide(&policy(RestartStrategy::Bounded, bounded_window.clone()), DecideStep {
        restart_count_in_window: 2,
        logical_step: 10,
    });
    assert_eq!(denied.decision, "deny");
    assert_eq!(denied.diagnostics, vec!["restart budget exhausted".to_owned()]);

    let cases = [
        (policy(RestartStrategy::Never, None), 0, "restart strategy never denies restart"),
        (
            policy(
                RestartStrategy::Bounded,
                Some(RestartWindow {
                    start_step: 0,
                    end_step: 5,
                    max_restarts: 2,
                }),
            ),
            0,
            "restart outside logical-time window",
        ),
        (
            policy(
                RestartStrategy::Bounded,
                Some(RestartWindow {
                    start_step: 11,
                    end_step: 20,
                    max_restarts: 2,
                }),
            ),
            0,
            "restart outside logical-time window",
        ),
        (policy(RestartStrategy::Bounded, None), 0, "bounded restart strategy requires restart window"),
    ];
    for (policy, count, expected) in cases {
        assert_eq!(
            decide(&policy, DecideStep {
                restart_count_in_window: count,
                logical_step: 10
            })
            .diagnostics,
            vec![expected.to_owned()]
        );
    }
    assert_eq!(
        decide(&policy(RestartStrategy::Bounded, bounded_window), DecideStep {
            restart_count_in_window: 1,
            logical_step: 10
        })
        .decision,
        "restart"
    );
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn supervisor_inputs_fail_closed() {
    let failure_ref = content_ref_from_bytes(b"child-failure");
    let inverted = policy(
        RestartStrategy::Bounded,
        Some(RestartWindow {
            start_step: 5,
            end_step: 4,
            max_restarts: 1,
        }),
    );
    let input = SupervisorDecisionInput {
        policy: &inverted,
        child_id: "child",
        child_failure_ref: &failure_ref,
        restart_count_in_window: 0,
        logical_step: 5,
        evidence_refs: &[],
    };
    assert_error_contains(
        supervisor_decision_receipt(&input).expect_err("inverted"),
        "restart window end precedes start",
    );
    let blank = SupervisorDecisionInput { child_id: " ", ..input };
    assert_error_contains(
        supervisor_decision_receipt(&blank).expect_err("blank"),
        "supervisor and child ids must be non-empty",
    );
    let bad_failure = SupervisorDecisionInput {
        child_failure_ref: "blake3:short",
        ..input
    };
    assert_error_contains(supervisor_decision_receipt(&bad_failure).expect_err("bad ref"), ", got blake3:short");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn monitor_notifications_bind_failure_refs_deterministically() {
    let policy_ref = content_ref_from_bytes(b"monitor-policy");
    let failure_ref = content_ref_from_bytes(b"service-failure");
    let input = MonitorInput {
        observer_id: "monitor:service",
        child_id: "service:frontend",
        child_failure_ref: &failure_ref,
        policy_refs: core::slice::from_ref(&policy_ref),
        evidence_refs: &[],
        logical_step: 11,
    };
    let first = monitor_receipt(&input).expect("first monitor receipt");
    let replay = monitor_receipt(&input).expect("replayed monitor receipt");
    assert_eq!(first.receipt_ref, replay.receipt_ref);
    assert_eq!(first.decision, "pass");

    let unpoliced = monitor_receipt(&MonitorInput {
        policy_refs: &[],
        ..input
    })
    .expect("unpoliced monitor");
    assert_eq!(unpoliced.decision, "deny");
    assert_eq!(unpoliced.diagnostics, vec!["monitor requires policy ref".to_owned()]);
    let blank = MonitorInput {
        observer_id: "",
        ..input
    };
    assert_error_contains(
        monitor_receipt(&blank).expect_err("blank"),
        "monitor observer and child ids must be non-empty",
    );
}

fn readiness_probe() -> LifecycleProbe {
    LifecycleProbe {
        kind: ProbeKind::Readiness,
        success: true,
        observed_generation: 1,
        probe_evidence_ref: content_ref_from_bytes(b"probe-ev"),
        status_condition_ref: Some(content_ref_from_bytes(b"status-ref")),
        policy_refs: vec![],
    }
}

#[test]
fn probe_result_status_refs_obey_lifecycle_reference_bound() {
    // r[verify molten.runtime_spine.lifecycle_probe_result_bound]
    let mut probes = vec![readiness_probe(); crate::phases::values::MAX_REFS];
    let max_refs = crate::phases::values::MAX_REFS;
    assert_eq!(validate_probe_results(&probes, 1).expect("exact lifecycle ref limit").len(), max_refs);
    probes.push(probes[0].clone());
    let error = validate_probe_results(&probes, 1).expect_err("additional status ref must be denied");
    assert!(error.to_string().contains("probe results exceed lifecycle bound"));
    probes.pop();
    let valid_ref = probes[0].probe_evidence_ref.clone();
    probes[0].probe_evidence_ref = "not-a-ref".to_string();
    let error = validate_probe_results(&probes, 1).expect_err("admitted malformed probe must still deny");
    assert!(error.to_string().contains("probe evidence ref"));
    probes[0].probe_evidence_ref = valid_ref;
    probes[0].observed_generation = 2;
    let error = validate_probe_results(&probes, 1).expect_err("admitted future generation must still deny");
    assert!(error.to_string().contains("probe observed generation 2 exceeds current 1"));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn readiness_probe_updates_status() {
    assert_eq!(evaluate_readiness(&readiness_probe(), 1).expect("readiness"), "ready");
    let failing = LifecycleProbe {
        success: false,
        ..readiness_probe()
    };
    assert_eq!(evaluate_readiness(&failing, 1).expect("not ready"), "not-ready");
    assert_error_contains(
        evaluate_readiness(&failing, 2).expect_err("stale"),
        "readiness probe observed generation 1 != current 2",
    );
    let liveness = LifecycleProbe {
        kind: ProbeKind::Liveness,
        ..readiness_probe()
    };
    assert_error_contains(
        evaluate_readiness(&liveness, 1).expect_err("kind"),
        "expected readiness probe but got Liveness",
    );
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn flapping_probes_are_detected_above_the_threshold() {
    let alternating: Vec<LifecycleProbe> = (0..4)
        .map(|index| LifecycleProbe {
            success: index % 2 == 0,
            ..readiness_probe()
        })
        .collect();
    assert_eq!(detect_flapping_probes(&alternating, 3).expect("flapping").len(), 1);
    assert!(detect_flapping_probes(&alternating, 4).expect("at threshold").is_empty());
    assert!(detect_flapping_probes(&alternating[..1], 0).expect("single").is_empty());
    let steady = vec![readiness_probe(); 4];
    assert!(detect_flapping_probes(&steady, 1).expect("steady").is_empty());
}
